use crate::runs::constants::{NODE_STOPPING_EVENT, NODES_PER_STATEMENT};
use crate::runs::types::StopEvent;
use chrono::{DateTime, TimeDelta, Utc};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::ControlTransaction;
use dagnet_store::store::models::Parameter;
use dagnet_store::store::types::Row;
use std::collections::BTreeMap;
use uuid::Uuid;
/// The Python steps each of `run_ids` reported stopping, by run, each with when its cancel grace ends.
pub(in crate::runs) async fn stopping_steps<E: StopEvent>(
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
            let run_id = stopping_run(row)?;
            if let Some((node_key, at)) = stopping_step::<E>(row)? {
                let latest: &mut DateTime<Utc> = steps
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

/// One stopping event's step, and when it reaches the end of its grace; none for another change.
fn stopping_step<E: StopEvent>(row: &Row) -> Result<Option<(String, DateTime<Utc>)>, ControlError> {
    let invalid = |error: String| ControlError::Invalid(format!("stopping event: {error}"));
    let at: DateTime<Utc> = serde_json::from_value(row["occurred_at"].clone())
        .map_err(|error| invalid(error.to_string()))?;
    let payload: serde_json::Value = match &row["payload"] {
        serde_json::Value::String(text) => {
            serde_json::from_str(text).map_err(|error| invalid(error.to_string()))?
        }
        other => other.clone(),
    };
    if payload.is_null() {
        return Ok(None);
    }
    let request: E = serde_json::from_value(payload["change"].clone())
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    let Some((node_key, grace_seconds)) = request.stopping() else {
        return Ok(None);
    };
    let until: DateTime<Utc> = at
        .checked_add_signed(TimeDelta::seconds(i64::from(grace_seconds)))
        .ok_or_else(|| invalid(format!("{node_key}'s grace of {grace_seconds}s overflows")))?;
    Ok(Some((node_key, until)))
}

fn stopping_run(row: &Row) -> Result<Uuid, ControlError> {
    let invocation: &str = row["invocation_id"].as_str().unwrap_or_default();
    let run_id: Uuid =
        Uuid::parse_str(invocation.trim_start_matches("scheduler/")).map_err(|error| {
            ControlError::Invalid(format!("stopping event of {invocation}: {error}"))
        })?;
    Ok(run_id)
}
