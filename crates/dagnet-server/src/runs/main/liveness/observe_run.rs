//! Observe one run and its current claim using the same database-clock snapshot.

use uuid::Uuid;

use crate::runs::constants::FORCE_CANCEL_REQUESTED_EVENT;
use crate::runs::main::liveness::stopping_until::stopping_until;
use crate::worker::models::RunObservation;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::decode_row::decode_row;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter, TransactionMode};

pub async fn observe_run<E: crate::runs::types::StopEvent>(
    store: &ControlStore,
    run_id: Uuid,
) -> Result<RunObservation, ControlError> {
    let transaction = begin(store, TransactionMode::Read).await?;
    let now = transaction.now;
    let (transaction, rows) = query(transaction, "SELECT r.status, r.cancel_requested_at, r.claimed_at, r.last_heartbeat_at, \
         CASE WHEN r.status IN ('queued','launched') THEN (SELECT MAX(e.occurred_at) FROM recall_events e \
         WHERE e.invocation_id=$3 AND e.event_type='run_launch_interrupted') END AS launch_interrupted_at, \
         $2 AS observed_at FROM {prefix}runs r WHERE r.run_id=$1",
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
        transaction
    } else {
        transaction
    };
    let (transaction, mut stopping) = stopping_until::<E>(transaction, &[run_id]).await?;
    state.stopping_until = stopping.remove(&run_id);
    commit(transaction).await?;
    Ok(state)
}
