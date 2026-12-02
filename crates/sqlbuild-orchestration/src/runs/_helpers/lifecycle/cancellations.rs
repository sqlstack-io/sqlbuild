//! Who cancelled a run and why, read from the run's cancel request event rather than stored again.

use std::collections::{BTreeMap, BTreeSet};

use uuid::Uuid;

use crate::runs::constants::{CANCEL_REQUESTED_EVENT, NODES_PER_STATEMENT};
use crate::runs::models::{RunChange, RunChangeRequest, RunRecord};
use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::models::{ControlTransaction, Parameter};

/// A run's cancel request: the stored actor, the person's display name when a person asked, and the reason given.
pub(crate) struct Cancellation {
    pub(crate) actor: String,
    pub(crate) name: Option<String>,
    pub(crate) reason: String,
}

impl Cancellation {
    /// `cancelled by <name, else actor>: <reason>`.
    pub(crate) fn by(&self) -> String {
        format!(
            "cancelled by {}: {}",
            self.name.as_deref().unwrap_or(&self.actor),
            self.reason
        )
    }
}

/// The cancel request of each of `run_ids` that has one, by run; a run takes only its first.
pub(crate) async fn cancellations(
    mut transaction: ControlTransaction,
    run_ids: &[Uuid],
) -> Result<(ControlTransaction, BTreeMap<Uuid, Cancellation>), ControlError> {
    let invocations: Vec<String> = run_ids
        .iter()
        .map(|run_id| format!("scheduler/{run_id}"))
        .collect();
    let mut requested: BTreeMap<Uuid, (String, String)> = BTreeMap::new();
    for chunk in invocations.chunks(NODES_PER_STATEMENT) {
        let rows;
        (transaction, rows) = query(
            transaction,
            &format!(
                "SELECT payload FROM recall_events WHERE event_type=$1 AND invocation_id IN ({}) ORDER BY storage_id",
                Parameter::placeholders(2..=chunk.len() + 1)
            ),
            std::iter::once(Parameter::Text(CANCEL_REQUESTED_EVENT.into()))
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
            if let RunChange::CancelRequested { actor, reason } = request.change {
                requested.entry(request.run_id).or_insert((actor, reason));
            }
        }
    }
    let mut people: BTreeSet<Uuid> = BTreeSet::new();
    for (actor, _) in requested.values() {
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
        .map(|(run_id, (actor, reason))| {
            let name = names.get(&actor).cloned();
            (
                run_id,
                Cancellation {
                    actor,
                    name,
                    reason,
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
    for run in runs.iter_mut() {
        if let Some(cancellation) = found.remove(&run.run_id) {
            run.cancelled_by = Some(cancellation.actor);
            run.canceller_name = cancellation.name;
            run.cancel_reason = Some(cancellation.reason);
        }
    }
    Ok(transaction)
}
