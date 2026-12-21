//! Heartbeats update only liveness; recovery is a durable transition in that same transaction.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::Parameter;
use dagnet_store::store::models::TransactionMode;
use dagnet_store::store::models::{ControlStore, ControlTransaction};

/// Refresh the authenticated worker's claim at the first attempt's database time and return the open transaction and cancellation state.
pub async fn refresh_claim(
    (store, reads): (&ControlStore, &ControlStore),
    (run_id, claim_id): (Uuid, Uuid),
    mut received: Option<DateTime<Utc>>,
    recovered: impl AsyncFnOnce(
        ControlTransaction,
        (Uuid, Uuid),
        Uuid,
    ) -> Result<(ControlTransaction, i64), ControlError>,
) -> Result<(ControlTransaction, bool), ControlError> {
    while let ControlStore::Postgres(pool) = reads {
        let (at, refreshed): (DateTime<Utc>, bool) = sqlx_core::query_as::query_as(
            &"WITH beat AS (SELECT COALESCE($3,statement_timestamp()) AS at), refreshed AS (\
             UPDATE {prefix}runs SET last_heartbeat_at=GREATEST(last_heartbeat_at,beat.at) FROM beat \
             WHERE run_id IN (SELECT run_id FROM {prefix}runs WHERE run_id=$1 AND worker_instance=$2 \
             AND status<>'unresponsive' FOR UPDATE SKIP LOCKED) RETURNING run_id) \
             SELECT at, EXISTS(SELECT FROM refreshed) FROM beat".replace("{prefix}",pool.host.prefix),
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
            "SELECT status, cancel_requested_at FROM {prefix}runs WHERE run_id=$1 AND worker_instance=$2",
            vec![Parameter::Id(run_id), Parameter::Id(claim_id)],
        )
        .await?;
        let row = rows.first().ok_or_else(|| {
            ControlError::Invalid("heartbeat does not belong to an active run claim".into())
        })?;
        if refreshed {
            return Ok((transaction, !row["cancel_requested_at"].is_null()));
        }
        commit(transaction).await?;
        if row.get("status").and_then(serde_json::Value::as_str) == Some("unresponsive") {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    }
    recover(store, (run_id, claim_id), received, recovered).await
}

/// Recovery facts share the writer with their projections. SQLite serializes all updates here.
async fn recover(
    store: &ControlStore,
    (run_id, claim_id): (Uuid, Uuid),
    received: Option<DateTime<Utc>>,
    recovered: impl AsyncFnOnce(
        ControlTransaction,
        (Uuid, Uuid),
        Uuid,
    ) -> Result<(ControlTransaction, i64), ControlError>,
) -> Result<(ControlTransaction, bool), ControlError> {
    let transaction = begin(store, TransactionMode::Write).await?;
    let now = received.unwrap_or(transaction.now);
    let (transaction, rows) = query(transaction,
        "UPDATE {prefix}runs SET last_heartbeat_at=CASE WHEN last_heartbeat_at>$1 THEN last_heartbeat_at ELSE $1 END \
         WHERE run_id=$2 AND worker_instance=$3 RETURNING run_id",
        vec![Parameter::Time(now), Parameter::Id(run_id), Parameter::Id(claim_id)]).await?;
    if rows.is_empty() {
        return Err(ControlError::Invalid(
            "heartbeat does not belong to an active run claim".into(),
        ));
    }
    let (mut transaction, rows) = query(
        transaction,
        "SELECT status, last_event_storage_id, cancel_requested_at FROM {prefix}runs WHERE run_id=$1",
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
        let event_id = Uuid::new_v5(&claim_id, format!("recovery/{previous}").as_bytes());
        let cursor;
        (transaction, cursor) = recovered(transaction, (run_id, claim_id), event_id).await?;
        (transaction, _) = query(
            transaction,
            "UPDATE {prefix}runs SET status='running', last_event_storage_id=$1 WHERE run_id=$2",
            vec![Parameter::Integer(cursor), Parameter::Id(run_id)],
        )
        .await?;
    }
    Ok((transaction, cancelled))
}
