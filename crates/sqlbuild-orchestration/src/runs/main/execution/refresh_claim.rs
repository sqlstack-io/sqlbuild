//! Heartbeats update only liveness; recovery is a durable transition in that same transaction.

use chrono::{DateTime, Utc};
use serde_json::json;
use uuid::Uuid;

use crate::lost_runs::models::StaleClaimTimeout;
use crate::runs::_helpers::lifecycle::claims::waiting_nodes;
use crate::runs::_helpers::lifecycle::events::append_run_event;
use crate::runs::_helpers::lifecycle::takeovers::granted_takeovers;
use crate::runs::models::{RunChange, RunChangeRequest};
use crate::worker::models::HeartbeatResponse;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::ControlStore;
use dagnet_store::store::models::Parameter;
use dagnet_store::store::models::TransactionMode;

/// Refresh the authenticated worker's claim at the first attempt's database time and return pending cancellation and node waits.
pub(crate) async fn refresh_claim(
    (store, reads): (&ControlStore, &ControlStore),
    (run_id, claim_id): (Uuid, Uuid),
    stale_claim_timeout: StaleClaimTimeout,
) -> Result<HeartbeatResponse, ControlError> {
    #[cfg(test)]
    let mut received = dagnet_store::store::testing::database_clock();
    #[cfg(not(test))]
    let mut received = None;
    while let ControlStore::Postgres(pool) = reads {
        let (at, refreshed): (DateTime<Utc>, bool) = sqlx_core::query_as::query_as(
            "WITH beat AS (SELECT COALESCE($3,statement_timestamp()) AS at), refreshed AS (\
             UPDATE sqb_runs SET last_heartbeat_at=GREATEST(last_heartbeat_at,beat.at) FROM beat \
             WHERE run_id IN (SELECT run_id FROM sqb_runs WHERE run_id=$1 AND worker_instance=$2 \
             AND status<>'unresponsive' FOR UPDATE SKIP LOCKED) RETURNING run_id) \
             SELECT at, EXISTS(SELECT FROM refreshed) FROM beat",
        )
        .bind(run_id)
        .bind(claim_id)
        .bind(received)
        .fetch_one(&pool.pool)
        .await?;
        received = Some(at);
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
        if refreshed {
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
    recover(store, (run_id, claim_id), (stale_claim_timeout, received)).await
}

/// Recovery facts share the writer with their projections. SQLite serializes all updates here.
async fn recover(
    store: &ControlStore,
    (run_id, claim_id): (Uuid, Uuid),
    (stale_claim_timeout, received): (StaleClaimTimeout, Option<DateTime<Utc>>),
) -> Result<HeartbeatResponse, ControlError> {
    let transaction = begin(store, TransactionMode::Write).await?;
    let now = received.unwrap_or(transaction.now);
    let (transaction, rows) = query(transaction,
        "UPDATE sqb_runs SET last_heartbeat_at=CASE WHEN last_heartbeat_at>$1 THEN last_heartbeat_at ELSE $1 END \
         WHERE run_id=$2 AND worker_instance=$3 RETURNING run_id",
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
    mut transaction: dagnet_store::store::models::ControlTransaction,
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
