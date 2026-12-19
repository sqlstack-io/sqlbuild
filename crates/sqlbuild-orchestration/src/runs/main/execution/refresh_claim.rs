//! Heartbeats update only liveness; recovery is a durable transition in that same transaction.

use serde_json::json;
use uuid::Uuid;

use crate::lost_runs::models::StaleClaimTimeout;
use crate::runs::_helpers::lifecycle::claims::waiting_nodes;
use crate::runs::_helpers::lifecycle::events::append_run_event;
use crate::runs::_helpers::lifecycle::takeovers::granted_takeovers;
use crate::runs::models::{RunChange, RunChangeRequest};
use crate::store::errors::ControlError;
use crate::store::main::begin::begin;
use crate::store::main::commit::commit;
use crate::store::main::query::query;
use crate::store::models::{ControlStore, Parameter, TransactionMode};
use crate::worker::models::HeartbeatResponse;

/// The worker identity is taken from its authenticated run token. Return whether cancellation is pending and the nodes the run still waits for.
pub(crate) async fn refresh_claim(
    (store, reads): (&ControlStore, &ControlStore),
    (run_id, claim_id): (Uuid, Uuid),
    stale_claim_timeout: StaleClaimTimeout,
) -> Result<HeartbeatResponse, ControlError> {
    while let ControlStore::Postgres(pool) = reads {
        #[cfg(test)]
        let now = crate::store::tests::clock_helpers::database_clock();
        #[cfg(not(test))]
        let now: Option<chrono::DateTime<chrono::Utc>> = None;
        let refreshed = sqlx_core::query::query(
            "UPDATE sqb_runs SET last_heartbeat_at=COALESCE($3,clock_timestamp()) \
             WHERE run_id IN (SELECT run_id FROM sqb_runs WHERE run_id=$1 AND worker_instance=$2 \
             AND status<>'unresponsive' FOR UPDATE SKIP LOCKED)",
        )
        .bind(run_id)
        .bind(claim_id)
        .bind(now)
        .execute(pool)
        .await?;
        let transaction = begin(reads, TransactionMode::Read).await?;
        let (transaction, rows) = query(
            transaction,
            "SELECT status, cancel_requested_at FROM sqb_runs WHERE run_id=$1 AND worker_instance=$2",
            vec![Parameter::Id(run_id), Parameter::Id(claim_id)],
        )
        .await?;
        let row = rows.first().ok_or_else(|| {
            ControlError::Invalid("heartbeat does not belong to an active run claim".into())
        })?;
        if refreshed.rows_affected() == 1 {
            return response(
                transaction,
                (run_id, claim_id),
                (stale_claim_timeout, !row["cancel_requested_at"].is_null()),
            )
            .await;
        }
        commit(transaction).await?;
        if row.get("status").and_then(serde_json::Value::as_str) == Some("unresponsive") {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    }
    recover(store, (run_id, claim_id), stale_claim_timeout).await
}

/// Recovery facts share the writer with their projections. SQLite serializes all updates here.
async fn recover(
    store: &ControlStore,
    (run_id, claim_id): (Uuid, Uuid),
    stale_claim_timeout: StaleClaimTimeout,
) -> Result<HeartbeatResponse, ControlError> {
    let transaction = begin(store, TransactionMode::Write).await?;
    let now = transaction.now;
    let (transaction, rows) = query(transaction,
        "UPDATE sqb_runs SET last_heartbeat_at=$1 WHERE run_id=$2 AND worker_instance=$3 RETURNING run_id",
        vec![Parameter::Time(now), Parameter::Id(run_id), Parameter::Id(claim_id)]).await?;
    if rows.is_empty() {
        return Err(ControlError::Invalid(
            "heartbeat does not belong to an active run claim".into(),
        ));
    }
    let (mut transaction, rows) = query(
        transaction,
        "SELECT status, last_event_storage_id, cancel_requested_at FROM sqb_runs WHERE run_id=$1",
        vec![Parameter::Id(run_id)],
    )
    .await?;
    let row = rows
        .first()
        .ok_or_else(|| ControlError::Invalid("claimed run does not exist".into()))?;
    let cancelled = row
        .get("cancel_requested_at")
        .is_some_and(|value| !value.is_null());
    if row.get("status").and_then(serde_json::Value::as_str) == Some("unresponsive") {
        let previous = row
            .get("last_event_storage_id")
            .and_then(serde_json::Value::as_i64)
            .ok_or_else(|| {
                ControlError::Invalid("run recovery is missing its preceding event".into())
            })?;
        let request = RunChangeRequest {
            event_id: Uuid::new_v5(&claim_id, format!("recovery/{previous}").as_bytes()),
            run_id,
            claim_id: Some(claim_id),
            change: RunChange::Recovered,
        };
        let cursor;
        (transaction, cursor) = append_run_event(
            transaction,
            (run_id, request.event_id),
            request.change.event_type(),
            json!({"change": request}),
        )
        .await?;
        (transaction, _) = query(
            transaction,
            "UPDATE sqb_runs SET status='running', last_event_storage_id=$1 WHERE run_id=$2",
            vec![Parameter::Integer(cursor), Parameter::Id(run_id)],
        )
        .await?;
    }
    response(
        transaction,
        (run_id, claim_id),
        (stale_claim_timeout, cancelled),
    )
    .await
}

async fn response(
    mut transaction: crate::store::models::ControlTransaction,
    (run_id, claim_id): (Uuid, Uuid),
    (stale_claim_timeout, cancelled): (StaleClaimTimeout, bool),
) -> Result<HeartbeatResponse, ControlError> {
    let waiting;
    (transaction, waiting) = waiting_nodes(transaction, run_id).await?;
    let takeovers;
    (transaction, takeovers) = granted_takeovers(
        transaction,
        (run_id, claim_id, stale_claim_timeout),
        &waiting,
    )
    .await?;
    commit(transaction).await?;
    Ok(HeartbeatResponse {
        cancel_requested: cancelled,
        waiting_nodes: waiting,
        takeovers,
    })
}
