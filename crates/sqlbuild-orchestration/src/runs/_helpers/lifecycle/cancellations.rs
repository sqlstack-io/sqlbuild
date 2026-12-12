//! Who cancelled a run and why, read from the run's cancel request event rather than stored again.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, TimeDelta, Utc};
use uuid::Uuid;

use crate::runs::constants::{
    CANCEL_REQUESTED_EVENT, FORCE_CANCEL_REQUESTED_EVENT, NODE_STOPPING_EVENT, NODES_PER_STATEMENT,
};
use crate::runs::models::{RunChange, RunChangeRequest, RunRecord};
use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::models::{ControlTransaction, Parameter};
use crate::store::types::Row;

/// A run's cancel request: the stored actor, the person's display name when a person asked, and the reason given.
pub(crate) struct Cancellation {
    pub(crate) actor: String,
    pub(crate) name: Option<String>,
    pub(crate) reason: String,
    /// Whether a person forced the cancel; the actor and reason are then the force's.
    pub(crate) forced: bool,
}

impl Cancellation {
    /// `cancelled by <name, else actor>: <reason>`, `cancelled (forced) by …` once forced.
    pub(crate) fn by(&self) -> String {
        format!(
            "cancelled{} by {}: {}",
            if self.forced { " (forced)" } else { "" },
            self.name.as_deref().unwrap_or(&self.actor),
            self.reason
        )
    }
}

/// The cancel request of each of `run_ids` that has one, by run; a run takes only its first, or the first force of it.
pub(crate) async fn cancellations(
    mut transaction: ControlTransaction,
    run_ids: &[Uuid],
) -> Result<(ControlTransaction, BTreeMap<Uuid, Cancellation>), ControlError> {
    let invocations: Vec<String> = run_ids
        .iter()
        .map(|run_id| format!("scheduler/{run_id}"))
        .collect();
    let mut requested: BTreeMap<Uuid, (String, String, bool)> = BTreeMap::new();
    for chunk in invocations.chunks(NODES_PER_STATEMENT) {
        let rows;
        (transaction, rows) = query(
            transaction,
            &format!(
                "SELECT payload FROM recall_events WHERE event_type IN ($1, $2) AND invocation_id IN ({}) ORDER BY storage_id",
                Parameter::placeholders(3..=chunk.len() + 2)
            ),
            [CANCEL_REQUESTED_EVENT, FORCE_CANCEL_REQUESTED_EVENT]
                .map(|event| Parameter::Text(event.into()))
                .into_iter()
                .chain(chunk.iter().cloned().map(Parameter::Text))
                .collect(),
        )
        .await?;
        for row in rows {
            let payload: serde_json::Value = match &row["payload"] {
                serde_json::Value::String(text) => serde_json::from_str(text)
                    .map_err(|error| ControlError::Invalid(error.to_string()))?,
                other => other.clone(),
            };
            let request: RunChangeRequest = serde_json::from_value(payload["change"].clone())
                .map_err(|error| ControlError::Invalid(error.to_string()))?;
            match request.change {
                RunChange::CancelRequested { actor, reason } => {
                    requested
                        .entry(request.run_id)
                        .or_insert((actor, reason, false));
                }
                RunChange::ForceCancelRequested { actor, reason } => {
                    let earlier = requested.get(&request.run_id);
                    if !earlier.is_some_and(|(_, _, forced)| *forced) {
                        requested.insert(request.run_id, (actor, reason, true));
                    }
                }
                _ => {}
            }
        }
    }
    let mut people: BTreeSet<Uuid> = BTreeSet::new();
    for (actor, _, _) in requested.values() {
        if let Some(principal) = actor.strip_prefix("principal:") {
            people.insert(principal.parse().map_err(|error: uuid::Error| {
                ControlError::Invalid(format!("cancel actor {actor} is not a principal: {error}"))
            })?);
        }
    }
    let people: Vec<Uuid> = people.into_iter().collect();
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    for chunk in people.chunks(NODES_PER_STATEMENT) {
        let rows;
        (transaction, rows) = query(
            transaction,
            &format!(
                "SELECT principal_id, name FROM sqb_principals WHERE principal_id IN ({})",
                Parameter::placeholders(1..=chunk.len())
            ),
            chunk.iter().copied().map(Parameter::Id).collect(),
        )
        .await?;
        for row in rows {
            let principal: Uuid = serde_json::from_value(row["principal_id"].clone())
                .map_err(|error| ControlError::Invalid(error.to_string()))?;
            if let Some(name) = row["name"].as_str() {
                names.insert(format!("principal:{principal}"), name.to_owned());
            }
        }
    }
    let found: BTreeMap<Uuid, Cancellation> = requested
        .into_iter()
        .map(|(run_id, (actor, reason, forced))| {
            let name = names.get(&actor).cloned();
            (
                run_id,
                Cancellation {
                    actor,
                    name,
                    reason,
                    forced,
                },
            )
        })
        .collect();
    Ok((transaction, found))
}

/// Fill in who cancelled each run asked to cancel, and why.
pub(crate) async fn with_cancellations(
    transaction: ControlTransaction,
    runs: &mut [RunRecord],
) -> Result<ControlTransaction, ControlError> {
    let asked: Vec<Uuid> = runs
        .iter()
        .filter(|run| run.cancel_requested_at.is_some())
        .map(|run| run.run_id)
        .collect();
    if asked.is_empty() {
        return Ok(transaction);
    }
    let (transaction, mut found) = cancellations(transaction, &asked).await?;
    let (transaction, mut stopping) = stopping_until(transaction, &asked).await?;
    for run in runs.iter_mut() {
        run.stopping_until = stopping.remove(&run.run_id);
        if let Some(cancellation) = found.remove(&run.run_id) {
            run.cancelled_by = Some(cancellation.actor);
            run.canceller_name = cancellation.name;
            run.cancel_reason = Some(cancellation.reason);
            run.cancel_forced = cancellation.forced;
        }
    }
    Ok(transaction)
}

/// When the last Python step each of `run_ids` reported stopping reaches the end of its cancel grace, by run.
pub(crate) async fn stopping_until(
    transaction: ControlTransaction,
    run_ids: &[Uuid],
) -> Result<(ControlTransaction, BTreeMap<Uuid, DateTime<Utc>>), ControlError> {
    let (transaction, steps) = stopping_steps(transaction, run_ids).await?;
    let until = steps
        .into_iter()
        .filter_map(|(run_id, steps)| Some((run_id, steps.into_values().max()?)))
        .collect();
    Ok((transaction, until))
}

/// The Python steps each of `run_ids` reported stopping, by run, each with when its cancel grace ends.
pub(crate) async fn stopping_steps(
    mut transaction: ControlTransaction,
    run_ids: &[Uuid],
) -> Result<
    (
        ControlTransaction,
        BTreeMap<Uuid, BTreeMap<String, DateTime<Utc>>>,
    ),
    ControlError,
> {
    let invocations: Vec<String> = run_ids
        .iter()
        .map(|run_id| format!("scheduler/{run_id}"))
        .collect();
    let mut steps: BTreeMap<Uuid, BTreeMap<String, DateTime<Utc>>> = BTreeMap::new();
    for chunk in invocations.chunks(NODES_PER_STATEMENT) {
        let rows;
        (transaction, rows) = query(
            transaction,
            &format!(
                "SELECT invocation_id, occurred_at, payload FROM recall_events WHERE event_type=$1 AND invocation_id IN ({})",
                Parameter::placeholders(2..=chunk.len() + 1)
            ),
            std::iter::once(Parameter::Text(NODE_STOPPING_EVENT.into()))
                .chain(chunk.iter().cloned().map(Parameter::Text))
                .collect(),
        )
        .await?;
        for row in &rows {
            let run_id = row
                .get("invocation_id")
                .and_then(serde_json::Value::as_str)
                .and_then(|id| id.strip_prefix("scheduler/"))
                .and_then(|id| Uuid::parse_str(id).ok());
            if let (Some(run_id), Some((node_key, at))) = (run_id, stopping_step(row)) {
                let latest = steps
                    .entry(run_id)
                    .or_default()
                    .entry(node_key)
                    .or_insert(at);
                *latest = (*latest).max(at);
            }
        }
    }
    Ok((transaction, steps))
}

/// One stopping event's step, and when it reaches the end of its grace.
fn stopping_step(row: &Row) -> Option<(String, DateTime<Utc>)> {
    let at: DateTime<Utc> = serde_json::from_value(row.get("occurred_at")?.clone()).ok()?;
    let payload: serde_json::Value = match row.get("payload")? {
        serde_json::Value::String(text) => serde_json::from_str(text).ok()?,
        other => other.clone(),
    };
    let Ok(Some(RunChange::NodeStopping {
        node_key,
        grace_seconds,
    })) = RunChange::stored(&payload)
    else {
        return None;
    };
    Some((
        node_key,
        at.checked_add_signed(TimeDelta::seconds(i64::from(grace_seconds)))?,
    ))
}
