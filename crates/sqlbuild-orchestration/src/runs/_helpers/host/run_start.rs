//! Accept only the authenticated worker's start, without taking the PostgreSQL control writer.

use std::time::Duration;

use uuid::Uuid;

use crate::runs::models::{RunChange, RunChangeRequest};
use dagnet_server::runs::main::lifecycle::change_run_in::change_run_in;
use dagnet_server::runs::models::RunAuthority;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::refresh_clock::refresh_clock;
use dagnet_store::store::models::Connection;
use dagnet_store::store::models::ControlStore;
use dagnet_store::store::models::ControlTransaction;
use dagnet_store::store::models::PostgresSession;
use dagnet_store::store::models::TransactionMode;

impl dagnet_server::health::types::RunStart for crate::runs::models::SqlRunHost {
    async fn record_start(
        store: &ControlStore,
        (run_id, claim_id): (Uuid, Uuid),
        event_id: Uuid,
    ) -> Result<bool, ControlError> {
        loop {
            match try_start(store, (run_id, claim_id), event_id).await {
                Err(ControlError::Database(sqlx_core::Error::Database(error)))
                    if matches!(error.code().as_deref(), Some("55P03" | "40P01")) =>
                {
                    tokio::time::sleep(Duration::from_millis(250)).await;
                }
                result => return result,
            }
        }
    }
}

/// A deadlock can abort the write after the initial locks. Replay the same event in a fresh transaction within the caller's deadline.
async fn try_start(
    store: &ControlStore,
    (run_id, claim_id): (Uuid, Uuid),
    event_id: Uuid,
) -> Result<bool, ControlError> {
    let transaction = start_transaction(store, run_id).await?;
    let request = RunChangeRequest {
        run_id,
        claim_id: Some(claim_id),
        event_id,
        change: RunChange::Started,
    };
    let (transaction, applied) = change_run_in::<crate::runs::models::SqlRunHost>(
        transaction,
        (RunAuthority::RunProcess { run_id, claim_id }, &request),
        None,
    )
    .await?;
    commit(transaction).await?;
    Ok(applied)
}

/// Lock the claim and exclude concurrent Recall inserts until the fact and its projection commit in cursor order; retry contention outside the shared connection.
async fn start_transaction(
    store: &ControlStore,
    run_id: Uuid,
) -> Result<ControlTransaction, ControlError> {
    let ControlStore::Postgres(pool) = store else {
        return begin(store, TransactionMode::Write).await;
    };
    let mut session = pool.begin().await?;
    sqlx_core::query::query("SELECT run_id FROM sqb_runs WHERE run_id=$1 FOR UPDATE NOWAIT")
        .bind(run_id)
        .execute(&mut *session)
        .await?;
    sqlx_core::query::query("LOCK TABLE recall_events IN SHARE ROW EXCLUSIVE MODE NOWAIT")
        .execute(&mut *session)
        .await?;
    refresh_clock(ControlTransaction {
        connection: Some(Connection::Postgres(PostgresSession {
            transaction: Some(session),
            hold: None,
            turn: None,
        })),
        store: store.clone(),
        now: chrono::Utc::now(),
        mode: TransactionMode::Write,
        changes: Default::default(),
        seen_hold: Duration::ZERO,
    })
    .await
}
