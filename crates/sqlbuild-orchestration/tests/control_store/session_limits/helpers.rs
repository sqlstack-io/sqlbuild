//! Disposable PostgreSQL stores whose sessions run past their limits.

use std::time::Duration;

use crate::control_store::tests::session_limits::test_types::CutOffReport;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store};
use crate::control_store::tests::store_test_types::Backend;
use crate::platform::_helpers::health::observations::observe_cut_off;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_server::health::main::report_session_cut_offs::report_session_cut_offs;
use dagnet_server::health::models::ServerHealth;
use dagnet_store::causes::main::control_cause::control_cause;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, PostgresStore, TransactionMode};
use futures_util::FutureExt;

use crate::control_store::constants::SQLBUILD_STORE_HOST;
use crate::store_recall::main::read_recall_view::read_recall_view;

/// The statement and idle-in-transaction limits a pooled session holds inside a `mode` transaction.
pub(super) async fn session_limits(mode: TransactionMode) -> Option<(String, String)> {
    let test_store = open_test_store(Backend::Postgres).await?;
    let transaction = begin(&test_store.store, mode).await.expect("begin");
    let (transaction, statement) = query(transaction, "SHOW statement_timeout", Vec::new())
        .await
        .expect("statement limit");
    let (transaction, idle) = query(
        transaction,
        "SHOW idle_in_transaction_session_timeout",
        Vec::new(),
    )
    .await
    .expect("idle limit");
    commit(transaction).await.expect("close");
    close_test_store(test_store).await;
    let setting = |rows: &[dagnet_store::store::types::Row], name: &str| {
        rows[0][name].as_str().unwrap_or_default().to_owned()
    };
    Some((
        setting(&statement, "statement_timeout"),
        setting(&idle, "idle_in_transaction_session_timeout"),
    ))
}

/// Run `session`'s statements in a transaction of its mode, lowering a limit, pausing, then running one PostgreSQL cuts off, and report the cut-off as the health probe does.
pub(super) async fn cut_off_session(
    (mode, limit, pause_ms, statement): (TransactionMode, &str, u64, &str),
) -> Option<CutOffReport> {
    let test_store = open_test_store(Backend::Postgres).await?;
    let store = &test_store.store;
    migrate_store(store).await.expect("migrate");
    let health = ServerHealth::new("test", false);
    health.attach_store(store);
    let transaction = begin(store, mode).await.expect("begin");
    let (transaction, _) = query(transaction, limit, Vec::new())
        .await
        .expect("lower the limit");
    tokio::time::sleep(Duration::from_millis(pause_ms)).await;
    let failed = query(transaction, statement, Vec::new())
        .await
        .expect_err("the control database cuts the session off");
    let cause = control_cause(&failed, (&Default::default(), false)).map(|cause| cause.case);
    let reported = report_session_cut_offs(store, &health, observe_cut_off)
        .await
        .expect("report the cut-off session");
    let health_case = health.control_cause().map(|cause| cause.case);
    let transaction = begin(store, TransactionMode::Read)
        .await
        .expect("read events");
    let (transaction, rows) = query(
        transaction,
        "SELECT payload FROM recall_events WHERE event_type='platform_control_session_cut_off'",
        Vec::new(),
    )
    .await
    .expect("platform events");
    commit(transaction).await.expect("close");
    close_test_store(test_store).await;
    Some(CutOffReport {
        cause,
        reported,
        health: health_case,
        events: rows
            .iter()
            .filter_map(|row| row["payload"]["platform"]["idle"].as_bool())
            .collect(),
    })
}

/// Read `view` on one session after a read dropped while beginning and a heartbeat on that session.
pub(super) async fn read_after_cancelled_read(view: &str) -> Option<Result<usize, ControlError>> {
    let test_store = open_test_store(Backend::Postgres).await?;
    migrate_store(&test_store.store).await.expect("migrate");
    // One session, with no ping on checkout, so the cancelled read's first poll sends BEGIN.
    let pool = sqlx_postgres::PgPoolOptions::new()
        .max_connections(1)
        .test_before_acquire(false)
        .connect(&test_store.address)
        .await
        .expect("open a one-session pool");
    let store = ControlStore::Postgres(PostgresStore {
        pool: pool.clone(),
        host: SQLBUILD_STORE_HOST,
    });
    assert!(
        read_recall_view(&store, (view, "none"), 1)
            .now_or_never()
            .is_none(),
        "the read waits for BEGIN's reply"
    );
    sqlx_core::query::query("SELECT statement_timestamp()")
        .execute(&pool)
        .await
        .expect("a query of its own");
    let read = read_recall_view(&store, (view, "none"), 1)
        .await
        .map(|rows| rows.len());
    pool.close().await;
    close_test_store(test_store).await;
    Some(read)
}
