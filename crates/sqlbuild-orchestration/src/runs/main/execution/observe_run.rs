//! Observe one run and its current claim using the same database-clock snapshot.

use chrono::{DateTime, TimeDelta, Utc};
use uuid::Uuid;

use crate::runs::constants::{FORCE_CANCEL_REQUESTED_EVENT, NODE_STOPPING_EVENT};
use crate::runs::models::{RunChange, RunObservation};
use crate::store::errors::ControlError;
use crate::store::main::{begin::begin, commit::commit, decode_row::decode_row, query::query};
use crate::store::models::{ControlStore, Parameter, TransactionMode};
use crate::store::types::Row;

pub async fn observe_run(
    store: &ControlStore,
    run_id: Uuid,
) -> Result<RunObservation, ControlError> {
    let transaction = begin(store, TransactionMode::Read).await?;
    let now = transaction.now;
    let (transaction, rows) = query(transaction, "SELECT r.status, r.cancel_requested_at, r.claimed_at, r.last_heartbeat_at, \
         CASE WHEN r.status IN ('queued','launched') THEN (SELECT MAX(e.occurred_at) FROM recall_events e \
         WHERE e.invocation_id=$3 AND e.event_type='run_launch_interrupted') END AS launch_interrupted_at, \
         $2 AS observed_at FROM sqb_runs r WHERE r.run_id=$1",
        vec![Parameter::Id(run_id), Parameter::Time(now), Parameter::Text(format!("scheduler/{run_id}"))]).await?;
    let mut state: RunObservation = decode_row(
        rows.into_iter()
            .next()
            .ok_or_else(|| ControlError::Invalid("launched run is missing".into()))?,
    )?;
    let transaction = if state.cancel_requested_at.is_some() {
        let (transaction, forced) = query(
            transaction,
            "SELECT 1 FROM recall_events WHERE invocation_id=$1 AND event_type=$2 LIMIT 1",
            vec![
                Parameter::Text(format!("scheduler/{run_id}")),
                Parameter::Text(FORCE_CANCEL_REQUESTED_EVENT.into()),
            ],
        )
        .await?;
        state.force_cancel_requested = !forced.is_empty();
        let (transaction, stopping) = query(
            transaction,
            "SELECT occurred_at, payload FROM recall_events WHERE invocation_id=$1 AND event_type=$2",
            vec![
                Parameter::Text(format!("scheduler/{run_id}")),
                Parameter::Text(NODE_STOPPING_EVENT.into()),
            ],
        )
        .await?;
        state.stopping_until = stopping.iter().filter_map(stopping_until).max();
        transaction
    } else {
        transaction
    };
    commit(transaction).await?;
    Ok(state)
}

/// When one stopping event's step reaches the end of its grace.
fn stopping_until(row: &Row) -> Option<DateTime<Utc>> {
    let at: DateTime<Utc> = serde_json::from_value(row.get("occurred_at")?.clone()).ok()?;
    let payload: serde_json::Value = match row.get("payload")? {
        serde_json::Value::String(text) => serde_json::from_str(text).ok()?,
        other => other.clone(),
    };
    let Ok(Some(RunChange::NodeStopping { grace_seconds, .. })) = RunChange::stored(&payload) else {
        return None;
    };
    at.checked_add_signed(TimeDelta::seconds(i64::from(grace_seconds)))
}
