//! An aged control store: months of Recall history, nearly all of it outside what a background statement deletes, so a statement that reads it shows its cost.

use chrono::{DateTime, TimeDelta, Utc};
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter, StoreHost, TransactionMode};

use crate::control_store::constants::SQLBUILD_STORE_HOST;
use crate::control_store::tests::aged_store::test_types::{
    AgedStore, AgedStoreDialect, StatementCost,
};
use crate::control_store::tests::store_helpers::{
    close_test_store, costliest_writer_turn, open_test_store_with,
};
use crate::control_store::tests::store_test_types::Backend;
use crate::platform::_helpers::maintenance::retention::{
    PLATFORM_RETENTION, page_deletion, retain,
};
use crate::store_migrations::main::migrate_store::migrate_store;

/// The page retention deletes per writer turn.
const DRAIN_PAGE: i64 = 1000;

/// History events in batches of this many, so no one statement holds the whole fixture.
const HISTORY_BATCH: i64 = 1_000_000;

/// One history event per row of the dialect's series: one in ten a platform heartbeat from the last hour and one an alert from the last hour; the rest other producers' run events from 60 days ago, past every platform horizon. `$1` is the last hour and `$2` 60 days ago.
const HISTORY_EVENTS: &str = "INSERT INTO recall_events (event_id, invocation_sequence, occurred_at, \
    event_type, event_kind, severity, producer, event_schema_version, payload, invocation_id, \
    invocation_started_at, schema_version, producer_version, ingested_at, content_hash) \
    SELECT 'history-' || i, i, CASE WHEN i % 10 < 2 THEN $1 ELSE $2 END, \
    CASE i % 10 WHEN 0 THEN 'platform_heartbeat' WHEN 1 THEN 'platform_location_failing' \
    WHEN 2 THEN 'run_started' ELSE 'run_node_finished' END, 'runtime', 'info', \
    CASE WHEN i % 10 < 2 THEN 'platform' WHEN i % 2 = 0 THEN 'scheduler' ELSE 'worker' END, \
    1, '{}', 'history/' || (i % 1000), $2, 1, '1', $2, 'history'";

/// One platform event of type `$5` per row of the dialect's series, all at `$1`.
const EXPIRED_EVENTS: &str = "INSERT INTO recall_events (event_id, invocation_sequence, occurred_at, \
    event_type, event_kind, severity, producer, event_schema_version, payload, invocation_id, \
    invocation_started_at, schema_version, producer_version, ingested_at, content_hash) \
    SELECT 'expired-' || CAST($5 AS TEXT) || '-' || i, i, $1, CAST($5 AS TEXT), 'runtime', 'info', \
    'platform', 1, '{}', 'platform/expired', $2, 1, '1', $2, 'expired'";

/// SQLite numbers rows `$3` to `$4` with a recursive query, reads a plan with EXPLAIN QUERY PLAN, and counts the work a statement does in VM steps.
pub(crate) const SQLITE_AGED_STORE: AgedStoreDialect = AgedStoreDialect {
    series: "FROM (WITH RECURSIVE n(i) AS (SELECT $3 UNION ALL SELECT i + 1 FROM n WHERE i < $4) \
        SELECT i FROM n)",
    explain: "EXPLAIN QUERY PLAN",
    plan_column: "detail",
    node_separator: "\n->",
};

/// PostgreSQL numbers rows `$3` to `$4` with generate_series, and reads a plan and the buffers a statement touches with EXPLAIN ANALYZE.
pub(crate) const POSTGRES_AGED_STORE: AgedStoreDialect = AgedStoreDialect {
    series: "FROM generate_series(CAST($3 AS BIGINT), CAST($4 AS BIGINT)) AS i",
    explain: "EXPLAIN (ANALYZE, BUFFERS)",
    plan_column: "QUERY PLAN",
    node_separator: "\n",
};

/// A migrated `backend` store holding `history` Recall events that no platform retention deletes, plus `expired` heartbeats and alerts that it does. Nothing runs ANALYZE, as nothing does on a production store, so a statement must find its index without planner statistics.
pub(crate) async fn aged_store(
    (backend, dialect): (Backend, &'static AgedStoreDialect),
    history: i64,
    (heartbeats, alerts): (i64, i64),
) -> Option<AgedStore> {
    let fixture = open_test_store_with(
        backend,
        StoreHost {
            stop_over_budget: |_| false,
            ..SQLBUILD_STORE_HOST
        },
    )
    .await?;
    migrate_store(&fixture.store).await.expect("migrate");
    let store = &fixture.store;
    let history_sql = format!("{HISTORY_EVENTS} {}", dialect.series);
    for first in (1..=history).step_by(HISTORY_BATCH as usize) {
        let last = (first + HISTORY_BATCH - 1).min(history);
        seed(store, &history_sql, |now| {
            vec![
                Parameter::Time(now - TimeDelta::hours(1)),
                Parameter::Time(now - TimeDelta::days(60)),
                Parameter::Integer(first),
                Parameter::Integer(last),
            ]
        })
        .await;
    }
    let expired_sql = format!("{EXPIRED_EVENTS} {}", dialect.series);
    for (count, days, event_type) in [
        (heartbeats, 3, "platform_heartbeat"),
        (alerts, 31, "platform_tick_overdue"),
    ] {
        seed(store, &expired_sql, |now| {
            vec![
                Parameter::Time(now - TimeDelta::days(days)),
                Parameter::Time(now - TimeDelta::days(days)),
                Parameter::Integer(1),
                Parameter::Integer(count),
                Parameter::Text(event_type.to_owned()),
            ]
        })
        .await;
    }
    Some(AgedStore { fixture, dialect })
}

/// Run one seeding statement with parameters taken at the store's clock.
async fn seed(
    store: &ControlStore,
    sql: &str,
    parameters: impl Fn(DateTime<Utc>) -> Vec<Parameter>,
) {
    let transaction = begin(store, TransactionMode::Write)
        .await
        .expect("begin seeding");
    let now = transaction.now;
    let (transaction, _) = query(transaction, sql, parameters(now))
        .await
        .expect("seed Recall history");
    commit(transaction).await.expect("commit seeding");
}

/// What platform retention costs on `aged`, then what a retention pass leaves: each platform deletion's measured work and the scans in its plan that read `recall_events` whole, the most VM steps a retention writer turn took on SQLite, and the expired and history events left.
pub(crate) async fn platform_retention_cost(
    aged: AgedStore,
) -> (Vec<StatementCost>, u64, i64, i64) {
    let store = &aged.fixture.store;
    let mut costs = Vec::new();
    for (name, deletion, days) in PLATFORM_RETENTION {
        let sql = page_deletion(store, deletion);
        costs.push(statement_cost(store, aged.dialect, (name, &sql, days)).await);
    }
    let (passed, (_, steps)) = costliest_writer_turn(retain(store, Default::default(), &[])).await;
    passed.expect("retention pass");
    let (expired, history) = (
        events_left(store, "expired-").await,
        events_left(store, "history-").await,
    );
    close_test_store(aged.fixture).await;
    (costs, steps, expired, history)
}

/// The events whose IDs start with `prefix`.
async fn events_left(store: &ControlStore, prefix: &str) -> i64 {
    let transaction = begin(store, TransactionMode::Read).await.expect("begin");
    let (transaction, rows) = query(
        transaction,
        "SELECT COUNT(*) AS left FROM recall_events WHERE event_id LIKE $1",
        vec![Parameter::Text(format!("{prefix}%"))],
    )
    .await
    .expect("count events left");
    commit(transaction).await.expect("close read");
    rows[0]["left"].as_i64().expect("count")
}

/// `sql` deleting one page of what is older than `days`, in a transaction rolled back so the retention pass after it still finds every expired event: the buffers its PostgreSQL plan touched and the VM steps SQLite took, with each node of its plan that reads `recall_events` whole.
async fn statement_cost(
    store: &ControlStore,
    dialect: &AgedStoreDialect,
    (name, sql, days): (&'static str, &str, i64),
) -> StatementCost {
    let ((buffers, scans), (_, steps)) = costliest_writer_turn(async {
        let transaction = begin(store, TransactionMode::Write).await.expect("begin");
        let parameters = vec![
            Parameter::Time(transaction.now - TimeDelta::days(days)),
            Parameter::Integer(DRAIN_PAGE),
        ];
        let (transaction, plan) = query(
            transaction,
            &format!("{} {sql}", dialect.explain),
            parameters.clone(),
        )
        .await
        .expect("explain");
        let (transaction, _) = query(transaction, sql, parameters)
            .await
            .expect("delete a page");
        drop(transaction);
        let lines: Vec<&str> = plan
            .iter()
            .filter_map(|row| row[dialect.plan_column].as_str())
            .collect();
        (
            plan_buffers(&lines),
            full_scans(&lines.join(dialect.node_separator)),
        )
    })
    .await;
    StatementCost {
        name,
        work: buffers + steps,
        full_scans: scans,
    }
}

/// The shared buffers a PostgreSQL plan's top node touched, hit or read; none for a SQLite plan.
fn plan_buffers(lines: &[&str]) -> u64 {
    lines
        .iter()
        .find(|line| line.trim_start().starts_with("Buffers:"))
        .into_iter()
        .flat_map(|line| line.split_whitespace())
        .filter_map(|token| {
            token
                .strip_prefix("hit=")
                .or_else(|| token.strip_prefix("read="))
        })
        .filter_map(|count| count.parse::<u64>().ok())
        .sum()
}

/// Each node of `plan` that reads `recall_events` whole: a sequential scan, a SQLite SCAN, or an index scan with no index condition, which walks the index end to end. Each node runs from its `->` to the next.
fn full_scans(plan: &str) -> Vec<String> {
    plan.split("->")
        .map(str::trim)
        .filter(|node| node.contains("recall_events"))
        .filter(|node| {
            node.starts_with("Seq Scan")
                || node.starts_with("SCAN ")
                || (node.contains("Index")
                    && node.contains(" Scan ")
                    && !node.contains("Index Cond"))
        })
        .map(|node| node.lines().next().unwrap_or_default().to_owned())
        .collect()
}
