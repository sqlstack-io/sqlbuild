//! An aged control store: months of Recall history, server requests and plans, nearly all of it outside what a background statement deletes, so a statement that reads it shows its cost.

use chrono::{DateTime, TimeDelta, Utc};
use dagnet_server::platform::constants::{
    LOCATION_RETENTION_DAYS, SENSOR_EVALUATION_RETENTION_DAYS,
};
use dagnet_server::platform::testing::location_history_pages;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{
    ControlStore, ControlTransaction, Parameter, StoreHost, TransactionMode,
};
use dagnet_store::store::testing::writer_turn_so_far;
use std::collections::HashMap;

use uuid::Uuid;

use crate::api::tests::state_history_helpers::{audit_results, fingerprints};
use crate::api::tests::warehouse_history_helpers::{batch, fixture, seed_target};
use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::constants::SQLBUILD_STORE_HOST;
use crate::control_store::tests::aged_store::test_types::{
    AgedStore, AgedStoreDialect, AgedTargetHistory, MeasuredRead, PagedDeletion, RetentionCost,
    RowsLeftCount, StatementCost,
};
use crate::control_store::tests::store_helpers::{
    close_test_store, costliest_writer_turn, open_test_store_with,
};
use crate::control_store::tests::store_test_types::{Backend, TestStore};
use crate::health::models::ServerRequestRetention;
use crate::platform::_helpers::location::health_events::health_event;
use crate::platform::_helpers::maintenance::retention::{PAGED_RETENTION, page_deletion, retain};
use crate::platform::main::health::report_location_health::report_location_health;
use crate::platform::models::{LocationHealth, LocationHealthReport};
use crate::runs::models::SinkDelivery;
use crate::runs::tests::helpers::{request, request_runs, snapshot};
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use crate::warehouse_metadata::main::ingest::ingest_audit_results::ingest_audit_results;
use crate::warehouse_metadata::main::ingest::ingest_fingerprints::ingest_fingerprints;
use crate::warehouse_metadata::main::ingest::ingest_statistics::ingest_statistics;

/// The page retention deletes per writer turn.
const DRAIN_PAGE: i64 = 1000;

/// History events in batches of this many, so no one statement holds the whole fixture.
const HISTORY_BATCH: i64 = 1_000_000;

/// One history event per row of the dialect's series, its ID `{uuid}` as stored event IDs are UUIDs: one in ten a platform heartbeat from the last hour and one an alert from the last hour; the rest other producers' run events from 60 days ago, past every platform horizon. `$1` is the last hour and `$2` 60 days ago.
const HISTORY_EVENTS: &str = "INSERT INTO recall_events (event_id, invocation_sequence, occurred_at, \
    event_type, event_kind, severity, producer, event_schema_version, payload, invocation_id, \
    invocation_started_at, schema_version, producer_version, ingested_at, content_hash) \
    SELECT {uuid}, i, CASE WHEN i % 10 < 2 THEN $1 ELSE $2 END, \
    CASE i % 10 WHEN 0 THEN 'platform_heartbeat' WHEN 1 THEN 'platform_location_failing' \
    WHEN 2 THEN 'run_started' ELSE 'run_node_finished' END, 'runtime', 'info', \
    CASE WHEN i % 10 < 2 THEN 'platform' WHEN i % 2 = 0 THEN 'scheduler' ELSE 'worker' END, \
    1, '{}', 'history/' || (i % 1000), $2, 1, '1', $2, 'history'";

/// One platform event of type `$5` per row of the dialect's series, its ID `{uuid}`, all at `$1`.
const EXPIRED_EVENTS: &str = "INSERT INTO recall_events (event_id, invocation_sequence, occurred_at, \
    event_type, event_kind, severity, producer, event_schema_version, payload, invocation_id, \
    invocation_started_at, schema_version, producer_version, ingested_at, content_hash) \
    SELECT {uuid}, i, $1, CAST($5 AS TEXT), 'runtime', 'info', \
    'platform', 1, '{}', 'platform/expired', $2, 1, '1', $2, 'expired'";

/// One recorded server request per row of the dialect's series, its ID `$5` then the row number, all at `$1`.
const SERVER_REQUEST_ROWS: &str = "INSERT INTO recall_server_requests (request_id, requested_at, \
    server_id, method, route, path, status, duration_ms, decode_wait_ms, decoded_nodes, decoded_mib, \
    store_statements, store_ms, invocation_id, invocation_started_at, schema_version, producer_version, \
    ingested_at, content_hash) \
    SELECT CAST($5 AS TEXT) || i, $1, 'server', 'GET', '/runs', '/runs', 200, 1, 0, 0, 0, 1, 1, \
    'server/history', $2, 1, '1', $2, 'history'";

/// One completed plan of location `$5`'s snapshot `$7` (target `$6`, generation `$8`) per row of the dialect's series, expired and completed at `$1` and requested at `$2`; `{uuid}` numbers each.
const PLAN_ROWS: &str = "INSERT INTO sqb_location_work (request_id, location_id, target, snapshot_id, \
    generation, request_json, requested_by, requested_at, expires_at, completed_at) \
    SELECT {uuid}, $5, $6, $7, $8, '{}', 'history', $2, $1, $1";

/// One location instance of location `$5`'s target `$2` per row of the dialect's series, last seen at `$1`; `{uuid}` numbers each. Instances stay as few in an old store as in a young one, so both hold the same handful.
const INSTANCE_ROWS: &str = "INSERT INTO sqb_location_instances (instance_id, location_id, target, \
    last_seen_at, health_json) SELECT {uuid}, $5, CAST($2 AS TEXT), $1, '{}'";

/// The sensor whose evaluations the store records: trigger `$1` of location `$2`'s target `$3` in snapshot `$4`.
const SENSOR_TRIGGER: &str = "INSERT INTO sqb_triggers (trigger_id, location_id, target, kind, name, \
    job_key, definition_json, snapshot_id) VALUES ($1, $2, $3, 'sensor', 'orders_landed', 'orders', '{}', $4)";

/// One evaluation phase `$2` of trigger `$5` per row of the dialect's series, at `$1`; `{uuid}` numbers each event and its evaluation.
const SENSOR_EVALUATION_ROWS: &str = "INSERT INTO sqb_sensor_evaluation_events (event_id, evaluation_id, \
    trigger_id, phase, occurred_at, fact_json) SELECT {uuid}, {uuid}, $5, CAST($2 AS TEXT), $1, '{}'";

/// DagNet's location history deletions, in the order `location_history_pages` gives them, each with the name its step carries and the days it keeps.
const LOCATION_HISTORY_STEPS: [(&str, i64); 3] = [
    ("pruning location work", LOCATION_RETENTION_DAYS),
    ("pruning location instances", LOCATION_RETENTION_DAYS),
    (
        "pruning sensor evaluations",
        SENSOR_EVALUATION_RETENTION_DAYS,
    ),
];

/// One diff for each plan.
const PLAN_DIFF_ROWS: &str = "INSERT INTO sqb_plan_diffs (request_id, model, diff_json) \
    SELECT request_id, 'orders', '{}' FROM sqb_location_work";

/// The tables that grow with a store's history, and the aliases the measured statements give them: a plan that reads one whole costs more as the store ages. Location instances are not among them: a store holds one per process session seen within the location horizon, however old it is, so their prune may read them whole.
const HISTORY_RELATIONS: [&str; 14] = [
    "recall_events",
    "recall_server_requests",
    "sqb_location_work",
    "w",
    "sqb_plan_diffs",
    "d",
    "sqb_sensor_evaluation_events",
    "e",
    "later",
    "sqb_warehouse_audit_results",
    "a",
    "n",
    "r",
    "cut",
];

/// History events per history server request and per completed plan: a store holds far fewer of either than events.
const PLANS_PER_EVENT: i64 = 5;

/// SQLite numbers rows `$3` to `$4` with a recursive query, none when `$3` is past `$4` as with generate_series, reads a plan with EXPLAIN QUERY PLAN, and counts the work a statement does in VM steps.
pub(crate) const SQLITE_AGED_STORE: AgedStoreDialect = AgedStoreDialect {
    series: "FROM (WITH RECURSIVE n(i) AS (SELECT $3 UNION ALL SELECT i + 1 FROM n WHERE i < $4) \
        SELECT i FROM n WHERE i <= $4)",
    uuid: "printf('00000000-0000-0000-0000-%012x', i)",
    explain: "EXPLAIN QUERY PLAN",
    plan_column: "detail",
    node_separator: "\n->",
    seconds_before: "strftime('%Y-%m-%dT%H:%M:%S', $1, '-' || i || ' seconds') || '.000000Z'",
    leading_columns: "SELECT '' AS index_name, '' AS table_name, '' AS leading_column WHERE 0",
};

/// PostgreSQL numbers rows `$3` to `$4` with generate_series, and reads a plan and the rows each of its nodes examined with EXPLAIN ANALYZE.
pub(crate) const POSTGRES_AGED_STORE: AgedStoreDialect = AgedStoreDialect {
    series: "FROM generate_series(CAST($3 AS BIGINT), CAST($4 AS BIGINT)) AS i",
    uuid: "CAST(lpad(to_hex(i), 32, '0') AS UUID)",
    explain: "EXPLAIN ANALYZE",
    plan_column: "QUERY PLAN",
    node_separator: "\n",
    seconds_before: "CAST($1 AS TIMESTAMPTZ) - i * INTERVAL '1 second'",
    leading_columns: "SELECT c.relname AS index_name, t.relname AS table_name, a.attname AS leading_column \
        FROM pg_index i JOIN pg_class c ON c.oid = i.indexrelid JOIN pg_class t ON t.oid = i.indrelid \
        JOIN pg_namespace n ON n.oid = c.relnamespace \
        JOIN pg_attribute a ON a.attrelid = i.indrelid AND a.attnum = i.indkey[0] \
        WHERE n.nspname = current_schema()",
};

/// A migrated `backend` store holding `history` Recall events, and a fifth as many server requests and completed plans with their diffs, that no retention deletes, plus `expired` rows of each kind past its horizon: heartbeats, alerts, server requests and plans. Nothing runs ANALYZE, as nothing does on a production store, so a statement must find its index without planner statistics.
pub(crate) async fn aged_store(
    (backend, dialect): (Backend, &'static AgedStoreDialect),
    history: i64,
    expired: i64,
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
    seed_recall_history(store, dialect, history, expired).await;
    let others = history / PLANS_PER_EVENT;
    let location = create_location(store, "orders", "test-owner")
        .await
        .expect("location");
    let published = publish_snapshot(store, &snapshot(location))
        .await
        .expect("publish");
    let plans_sql = format!("{PLAN_ROWS} {}", dialect.series).replace("{uuid}", dialect.uuid);
    for (age, (first, last)) in [
        (TimeDelta::hours(1), (1, others)),
        (TimeDelta::days(8), (others + 1, others + expired)),
    ] {
        for (first, last) in batches(first, last) {
            seed(store, &plans_sql, |now| {
                vec![
                    Parameter::Time(now - age),
                    Parameter::Time(now - age - TimeDelta::hours(1)),
                    Parameter::Integer(first),
                    Parameter::Integer(last),
                    Parameter::Id(location),
                    Parameter::Text(published.target.clone()),
                    Parameter::Id(published.snapshot_id),
                    Parameter::Integer(published.generation),
                ]
            })
            .await;
        }
    }
    seed(store, PLAN_DIFF_ROWS, |_| Vec::new()).await;
    let instances_sql =
        format!("{INSTANCE_ROWS} {}", dialect.series).replace("{uuid}", dialect.uuid);
    for (age, (first, last)) in [
        (TimeDelta::hours(1), (1, expired)),
        (TimeDelta::days(8), (expired + 1, 2 * expired)),
    ] {
        seed(store, &instances_sql, |now| {
            vec![
                Parameter::Time(now - age),
                Parameter::Text(published.target.clone()),
                Parameter::Integer(first),
                Parameter::Integer(last),
                Parameter::Id(location),
            ]
        })
        .await;
    }
    let trigger = uuid::Uuid::now_v7();
    seed(store, SENSOR_TRIGGER, |_| {
        vec![
            Parameter::Id(trigger),
            Parameter::Id(location),
            Parameter::Text(published.target.clone()),
            Parameter::Id(published.snapshot_id),
        ]
    })
    .await;
    let evaluations_sql =
        format!("{SENSOR_EVALUATION_ROWS} {}", dialect.series).replace("{uuid}", dialect.uuid);
    for (phase, age, (first, last)) in [
        ("requested", TimeDelta::hours(1), (1, others)),
        (
            "completed",
            TimeDelta::days(8),
            (others + 1, others + expired),
        ),
    ] {
        for (first, last) in batches(first, last) {
            seed(store, &evaluations_sql, |now| {
                vec![
                    Parameter::Time(now - age),
                    Parameter::Text(phase.to_owned()),
                    Parameter::Integer(first),
                    Parameter::Integer(last),
                    Parameter::Id(trigger),
                ]
            })
            .await;
        }
    }
    Some(AgedStore {
        fixture,
        dialect,
        sampled_plans: [(1, 1), (others, others), (others + 1, others + expired)],
    })
}

/// `history` Recall events and a fifth as many server requests, as `aged_store` describes them, plus `expired` heartbeats, alerts and server requests past their horizons.
pub(crate) async fn seed_recall_history(
    store: &ControlStore,
    dialect: &'static AgedStoreDialect,
    history: i64,
    expired: i64,
) {
    let history_sql =
        format!("{HISTORY_EVENTS} {}", dialect.series).replace("{uuid}", dialect.uuid);
    for (first, last) in batches(1, history) {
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
    let expired_sql =
        format!("{EXPIRED_EVENTS} {}", dialect.series).replace("{uuid}", dialect.uuid);
    // Each expired series numbers its rows after the history and the series before it, so every event ID differs.
    for (offset, (days, event_type)) in [(3, "platform_heartbeat"), (31, "platform_tick_overdue")]
        .into_iter()
        .enumerate()
    {
        let first: i64 = history + 1 + expired * i64::try_from(offset).unwrap_or(0);
        seed(store, &expired_sql, |now| {
            vec![
                Parameter::Time(now - TimeDelta::days(days)),
                Parameter::Time(now - TimeDelta::days(days)),
                Parameter::Integer(first),
                Parameter::Integer(first + expired - 1),
                Parameter::Text(event_type.to_owned()),
            ]
        })
        .await;
    }
    let others = history / PLANS_PER_EVENT;
    let requests_sql = format!("{SERVER_REQUEST_ROWS} {}", dialect.series);
    for (prefix, age, (first, last)) in [
        ("request-", TimeDelta::hours(1), (1, others)),
        ("expired-request-", TimeDelta::days(31), (1, expired)),
    ] {
        for (first, last) in batches(first, last) {
            seed(store, &requests_sql, |now| {
                vec![
                    Parameter::Time(now - age),
                    Parameter::Time(now - age),
                    Parameter::Integer(first),
                    Parameter::Integer(last),
                    Parameter::Text(prefix.to_owned()),
                ]
            })
            .await;
        }
    }
}

/// Rows `first` to `last` in batches of `HISTORY_BATCH`, so no one statement holds the whole fixture.
fn batches(first: i64, last: i64) -> impl Iterator<Item = (i64, i64)> {
    (first..=last)
        .step_by(HISTORY_BATCH as usize)
        .map(move |start| (start, (start + HISTORY_BATCH - 1).min(last)))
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

/// What retention costs on `aged`, then what a retention pass leaves: each paged deletion's measured work and the scans in its plan that read a history table whole, the most VM steps a retention writer turn took on SQLite, and the rows past their horizon and the history rows left.
pub(crate) async fn retention_cost(aged: AgedStore) -> RetentionCost {
    let store = &aged.fixture.store;
    let (location_pages, location_page) = location_history_pages();
    let mut deletions: Vec<PagedDeletion> = PAGED_RETENTION
        .into_iter()
        .map(|(name, deletion, horizon)| PagedDeletion {
            name,
            sql: page_deletion(store, deletion),
            page: DRAIN_PAGE,
            cutoff: Box::new(move |now| horizon(now, ServerRequestRetention::default())),
        })
        .collect();
    let [work, instances, evaluations] = location_pages;
    deletions.extend(
        LOCATION_HISTORY_STEPS
            .into_iter()
            .zip([work, instances, evaluations])
            .map(|((name, days), sql)| PagedDeletion {
                name,
                sql: sql.to_owned(),
                page: location_page,
                cutoff: Box::new(move |now| now - TimeDelta::days(days)),
            }),
    );
    let mut statements = Vec::new();
    for measured in 1..=deletions.len() {
        statements.push(statement_cost(store, aged.dialect, &deletions[..measured]).await);
    }
    let (passed, (_, costliest_turn)) =
        costliest_writer_turn(retain(store, Default::default(), &[])).await;
    passed.expect("retention pass");
    let mut left = Vec::new();
    for (sql, parameter) in rows_left_counts() {
        left.push(rows_left(store, sql, parameter).await);
    }
    let sampled_sql = format!(
        "SELECT COUNT(*) AS left FROM sqb_plan_diffs WHERE request_id IN (SELECT {} {})",
        aged.dialect.uuid, aged.dialect.series
    )
    .replace("$3", "$1")
    .replace("$4", "$2");
    let mut sampled_diffs = [0; 3];
    for (sampled, (first, last)) in sampled_diffs.iter_mut().zip(aged.sampled_plans) {
        let transaction = begin(store, TransactionMode::Read).await.expect("begin");
        let parameters = vec![Parameter::Integer(first), Parameter::Integer(last)];
        let (transaction, rows) = query(transaction, &sampled_sql, parameters)
            .await
            .expect("count sampled diffs");
        commit(transaction).await.expect("close read");
        *sampled = rows[0]["left"].as_i64().expect("count");
    }
    close_test_store(aged.fixture).await;
    RetentionCost {
        statements,
        costliest_turn,
        expired_left: [left[0], left[2], left[4], left[6], left[8], left[10]],
        history_left: [left[1], left[3], left[5], left[7], left[9], left[11]],
        sampled_diffs,
    }
}

/// Counts of the rows past their horizon, then the history rows, of each kind: events, server requests, plans, plan diffs, location instances and sensor evaluations, each with the parameter it takes at the store's clock. A diff is history while its plan is.
fn rows_left_counts() -> [RowsLeftCount; 12] {
    const EVENTS: &str = "SELECT COUNT(*) AS left FROM recall_events WHERE content_hash = $1";
    const REQUESTS: &str =
        "SELECT COUNT(*) AS left FROM recall_server_requests WHERE request_id LIKE $1";
    [
        (EVENTS, |_| Parameter::Text("expired".to_owned())),
        (EVENTS, |_| Parameter::Text("history".to_owned())),
        (REQUESTS, |_| {
            Parameter::Text("expired-request-%".to_owned())
        }),
        (REQUESTS, |_| Parameter::Text("request-%".to_owned())),
        (
            "SELECT COUNT(*) AS left FROM sqb_location_work WHERE expires_at < $1",
            |now| Parameter::Time(now - TimeDelta::days(LOCATION_RETENTION_DAYS)),
        ),
        (
            "SELECT COUNT(*) AS left FROM sqb_location_work WHERE expires_at >= $1",
            |now| Parameter::Time(now - TimeDelta::days(LOCATION_RETENTION_DAYS)),
        ),
        (
            "SELECT COUNT(*) AS left FROM sqb_plan_diffs d WHERE NOT EXISTS (SELECT 1 FROM \
                sqb_location_work w WHERE w.request_id = d.request_id AND w.expires_at >= $1)",
            |now| Parameter::Time(now - TimeDelta::days(LOCATION_RETENTION_DAYS)),
        ),
        (
            "SELECT COUNT(*) AS left FROM sqb_plan_diffs d JOIN sqb_location_work w \
                ON w.request_id = d.request_id WHERE w.expires_at >= $1",
            |now| Parameter::Time(now - TimeDelta::days(LOCATION_RETENTION_DAYS)),
        ),
        (
            "SELECT COUNT(*) AS left FROM sqb_location_instances WHERE last_seen_at < $1",
            |now| Parameter::Time(now - TimeDelta::days(LOCATION_RETENTION_DAYS)),
        ),
        (
            "SELECT COUNT(*) AS left FROM sqb_location_instances WHERE last_seen_at >= $1",
            |now| Parameter::Time(now - TimeDelta::days(LOCATION_RETENTION_DAYS)),
        ),
        (
            "SELECT COUNT(*) AS left FROM sqb_sensor_evaluation_events WHERE occurred_at < $1",
            |now| Parameter::Time(now - TimeDelta::days(SENSOR_EVALUATION_RETENTION_DAYS)),
        ),
        (
            "SELECT COUNT(*) AS left FROM sqb_sensor_evaluation_events WHERE occurred_at >= $1",
            |now| Parameter::Time(now - TimeDelta::days(SENSOR_EVALUATION_RETENTION_DAYS)),
        ),
    ]
}

/// The count `sql` reads with its parameter taken at the store's clock.
async fn rows_left(
    store: &ControlStore,
    sql: &str,
    parameter: fn(DateTime<Utc>) -> Parameter,
) -> i64 {
    let transaction = begin(store, TransactionMode::Read).await.expect("begin");
    let now = transaction.now;
    let (transaction, rows) = query(transaction, sql, vec![parameter(now)])
        .await
        .expect("count rows left");
    commit(transaction).await.expect("close read");
    rows[0]["left"].as_i64().expect("count")
}

/// The last of `deletions` deleting one page, after the ones before it each delete theirs as a pass does, in a transaction rolled back so the retention pass after it still finds every expired row: the rows its PostgreSQL plan's nodes examined and the VM steps SQLite took for it alone, with each node of its plan that reads a history table whole.
async fn statement_cost(
    store: &ControlStore,
    dialect: &AgedStoreDialect,
    deletions: &[PagedDeletion],
) -> StatementCost {
    let (measured, earlier) = deletions.split_last().expect("a deletion to measure");
    let ((examined, steps, scans), _) = costliest_writer_turn(async {
        let mut transaction = begin(store, TransactionMode::Write).await.expect("begin");
        let now = transaction.now;
        let parameters = |deletion: &PagedDeletion| {
            vec![
                Parameter::Time((deletion.cutoff)(now)),
                Parameter::Integer(deletion.page),
            ]
        };
        for deletion in earlier {
            (transaction, _) = query(transaction, &deletion.sql, parameters(deletion))
                .await
                .expect("delete what the pass deletes first");
        }
        let (transaction, cost) =
            measured_run(transaction, dialect, (&measured.sql, parameters(measured))).await;
        drop(transaction);
        cost
    })
    .await;
    StatementCost {
        name: measured.name,
        work: examined + steps,
        full_scans: scans,
    }
}

/// `sql` read once with `parameters` at the store's clock, in a writer turn rolled back afterwards, so SQLite counts its VM steps: what it costs, as `statement_cost` measures a deletion.
pub(crate) async fn read_cost(
    store: &ControlStore,
    dialect: &AgedStoreDialect,
    (name, sql, parameters): MeasuredRead<'_>,
) -> StatementCost {
    let ((examined, steps, scans), _) = costliest_writer_turn(async {
        let transaction = begin(store, TransactionMode::Write).await.expect("begin");
        let now = transaction.now;
        let (transaction, cost) = measured_run(transaction, dialect, (sql, parameters(now))).await;
        drop(transaction);
        cost
    })
    .await;
    StatementCost {
        name,
        work: examined + steps,
        full_scans: scans,
    }
}

/// `sql`'s plan, then `sql` run once in `transaction`: the rows its PostgreSQL plan's nodes examined, the VM steps SQLite took for it, and each node of its plan that reads a history table whole.
async fn measured_run(
    transaction: ControlTransaction,
    dialect: &AgedStoreDialect,
    (sql, parameters): (&str, Vec<Parameter>),
) -> (ControlTransaction, (u64, u64, Vec<String>)) {
    let (transaction, leading) = query(transaction, dialect.leading_columns, Vec::new())
        .await
        .expect("leading index columns");
    let leading: HashMap<&str, (&str, &str)> = leading
        .iter()
        .filter_map(|row| {
            Some((
                row["index_name"].as_str()?,
                (row["table_name"].as_str()?, row["leading_column"].as_str()?),
            ))
        })
        .collect();
    let (transaction, plan) = query(
        transaction,
        &format!("{} {sql}", dialect.explain),
        parameters.clone(),
    )
    .await
    .expect("explain");
    let before = writer_turn_so_far().expect("counted writer turn").now.1;
    let (transaction, _) = query(transaction, sql, parameters)
        .await
        .expect("measured statement");
    let steps = writer_turn_so_far().expect("counted writer turn").now.1 - before;
    let lines: Vec<&str> = plan
        .iter()
        .filter_map(|row| row[dialect.plan_column].as_str())
        .collect();
    let cost = (
        plan_rows(&lines),
        steps,
        full_scans(&lines.join(dialect.node_separator), &leading),
    );
    (transaction, cost)
}

/// The rows a PostgreSQL plan's nodes examined: each node's rows, and those its filter or index recheck removed, as PostgreSQL averages them per loop (with decimals from version 18), times its loops; none for a SQLite plan. Unlike the buffers a plan touches, which move with index depth, hint bits and dead tuples, the count is the same for the same plan and data.
fn plan_rows(lines: &[&str]) -> u64 {
    let number = |line: &str, key: &str| -> Option<f64> {
        let (_, rest) = line.split_once(key)?;
        rest.split(|c: char| !(c.is_ascii_digit() || c == '.'))
            .next()?
            .parse()
            .ok()
    };
    let (_, examined) = lines.iter().fold((1.0, 0.0), |(loops, examined), line| {
        let actual = line.split_once("(actual ").map(|(_, actual)| actual);
        let loops = actual
            .and_then(|actual| number(actual, "loops="))
            .unwrap_or(loops);
        let rows = actual
            .and_then(|actual| number(actual, "rows="))
            .or_else(|| number(line, "Rows Removed by Filter: "))
            .or_else(|| number(line, "Rows Removed by Index Recheck: "))
            .unwrap_or(0.0);
        (loops, examined + rows * loops)
    });
    examined.round() as u64
}

/// Each node of `plan` that reads a history table whole: a sequential scan, a SQLite SCAN, an index scan with no index condition, or, by `leading` (each index's table and leading column), an index or bitmap index scan of a history table's index whose condition leaves its leading column out; each of the last two walks the index end to end. Each node runs from its `->` to the next. PostgreSQL names the table a node scans after ` on `, and its index after `using ` or, for a bitmap index scan, after ` on `; SQLite names its alias after `SCAN `.
fn full_scans(plan: &str, leading: &HashMap<&str, (&str, &str)>) -> Vec<String> {
    plan.split("->")
        .map(str::trim)
        .filter(|node| {
            let first_line = node.lines().next().unwrap_or_default();
            let scanned = first_line
                .split_once(" on ")
                .map(|(_, rest)| rest)
                .or_else(|| first_line.strip_prefix("SCAN "))
                .and_then(|rest| rest.split_whitespace().next())
                .unwrap_or_default();
            let whole = node.starts_with("Seq Scan")
                || node.starts_with("SCAN ")
                || (node.contains("Index")
                    && node.contains(" Scan ")
                    && !node.contains("Index Cond"));
            (HISTORY_RELATIONS.contains(&scanned) && whole) || walks_index(node, leading)
        })
        .map(|node| node.lines().next().unwrap_or_default().to_owned())
        .collect()
}

/// Whether PostgreSQL plan node `node` scans an index of a history table whose leading column its index condition leaves out, reading every entry of the index however few rows it returns.
fn walks_index(node: &str, leading: &HashMap<&str, (&str, &str)>) -> bool {
    let first_line = node.lines().next().unwrap_or_default();
    first_line
        .split_once("using ")
        .map(|(_, rest)| rest)
        .or_else(|| first_line.strip_prefix("Bitmap Index Scan on "))
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|index| leading.get(index))
        .filter(|(table, _)| HISTORY_RELATIONS.contains(table))
        .is_some_and(|(_, column)| {
            node.lines()
                .find_map(|line| line.trim_start().strip_prefix("Index Cond: "))
                .is_some_and(|condition| {
                    !condition
                        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                        .any(|word| word == *column)
                })
        })
}

/// Copies of run `$5`, one per row of the dialect's series, each an ended run of job `'job_' || i % 20` at `$1` less `i` seconds, its last event's storage ID `$2` less `i`, so later runs' are higher; one in 25 failed. `{uuid}` numbers each.
const RUN_ROWS: &str = "INSERT INTO sqb_runs (run_id, location_id, target, snapshot_id, kind, origin, \
    job_key, root_run_id, requested_by, selection_json, request_json, write_set_digest, status, \
    queued_at, started_at, ended_at, node_counts_json, ignored_audit_failures, last_event_storage_id) \
    SELECT {uuid}, t.location_id, t.target, t.snapshot_id, t.kind, t.origin, \
    CASE WHEN i % 20 < 10 THEN 'job_0' ELSE 'job_' END || (i % 20), {uuid}, 'history', \
    t.selection_json, t.request_json, t.write_set_digest, \
    CASE WHEN i % 25 = 0 THEN 'failed' ELSE 'success' END, {at}, {at}, {at}, t.node_counts_json, 0, $2 - i \
    FROM sqb_runs t CROSS JOIN (SELECT i {series}) AS s WHERE t.run_id = $5";

/// The run the history's runs copy, as the scheduler queues one.
const TEMPLATE_RUN: u128 = 0x4157_0000;

/// A finished node for each history run of job `$2` and each of the snapshot `$1`'s nodes from `$3` up to `$4`, finished and changed at its run's last event, as a worker's report records them.
const RUN_NODE_ROWS: &str = "INSERT INTO sqb_run_nodes (run_id, node_key, status, writes, kind, \
    started_at, ended_at, rows_affected, warning_count, finished_storage_id, changed_storage_id) \
    SELECT r.run_id, n.node_key, 'success', TRUE, 'node', r.started_at, r.ended_at, 100, 0, \
    r.last_event_storage_id, r.last_event_storage_id \
    FROM sqb_runs r CROSS JOIN sqb_snapshot_nodes n WHERE r.requested_by = 'history' \
    AND r.job_key = $2 AND n.snapshot_id = $1 AND n.node_key >= $3 AND n.node_key < $4";

/// Copies of the one row `$2` a table holds after its real ingestion, one per row of the dialect's series, each observed at `$1` less `i` seconds and about model or check `wide_` 1000 plus `i % $5`, four digits as the snapshot names them on both backends; `{columns}` are the table's other columns, copied as they are.
const HISTORY_COPIES: &str = "INSERT INTO {table} (event_id, observed_at, received_at, {named}, {columns}) \
    SELECT {uuid}, {at}, {at}, 'wide_' || (1000 + i % $5) || '{suffix}', {columns} \
    FROM {table} CROSS JOIN (SELECT i {series}) AS s WHERE event_id = $2";

/// The tables whose history a target keeps, each with the column naming its model or check, what follows the model's name there, and the columns its copies keep from the ingested row.
const TARGET_HISTORY_TABLES: [(&str, &str, &str, &str); 3] = [
    (
        "sqb_warehouse_audit_results",
        "binding_key",
        ".valid",
        "location_id, target, state_database, state_schema, audit_name, outcome, record_json, scan_id, ignored",
    ),
    (
        "sqb_warehouse_statistics",
        "relation_name",
        "",
        "location_id, target, state_database, state_schema, record_json",
    ),
    (
        "sqb_warehouse_fingerprints",
        "node_name",
        "",
        "location_id, target, source_event_id, definition_text_hash, record_json, state_database, \
         state_schema, node_type, target_database, target_schema, target_name, scan_id",
    ),
];

/// The history `size` describes for `scope`'s target and its published snapshot: runs of its jobs, each with its job's nodes, then check results, statistics and fingerprints, each copied from one record ingested through the real path, so every copy is a record the reads know how to read. Times spread back from now, a second apart.
pub(crate) async fn seed_target_history(
    store: &ControlStore,
    dialect: &'static AgedStoreDialect,
    (scope, session_id, (snapshot_id, generation)): ((Uuid, &str), Uuid, (Uuid, i64)),
    size: &AgedTargetHistory,
) {
    let location = scope.0;
    request_runs(
        store,
        &[request(
            (location, snapshot_id),
            TEMPLATE_RUN,
            0,
            &["model:wide_1000"],
        )],
    )
    .await;
    let runs_sql = RUN_ROWS
        .replace("{uuid}", dialect.uuid)
        .replace("{at}", dialect.seconds_before)
        .replace("{series}", dialect.series);
    for (first, last) in batches(1, size.runs) {
        seed(store, &runs_sql, |now| {
            vec![
                Parameter::Time(now),
                Parameter::Integer(size.runs + 1),
                Parameter::Integer(first),
                Parameter::Integer(last),
                Parameter::Id(Uuid::from_u128(TEMPLATE_RUN)),
            ]
        })
        .await;
    }
    // Each job builds its slice of the snapshot's nodes, in the order of their keys.
    let keys: Vec<String> = keyed(store, snapshot_id).await;
    let jobs = 20;
    for job in 0..jobs {
        let slice = |index: usize| keys.get(index * keys.len() / jobs);
        let (Some(low), high) = (slice(job), slice(job + 1)) else {
            continue;
        };
        let high = high
            .cloned()
            .unwrap_or_else(|| format!("{}~", keys[keys.len() - 1]));
        seed(store, RUN_NODE_ROWS, |_| {
            vec![
                Parameter::Id(snapshot_id),
                Parameter::Text(format!("job_{job:02}")),
                Parameter::Text(low.clone()),
                Parameter::Text(high.clone()),
            ]
        })
        .await;
    }
    ingest_history_templates(store, scope, (session_id, generation)).await;
    for (table, size) in TARGET_HISTORY_TABLES.into_iter().zip([
        (size.audit_results, size.checks),
        (size.statistics, size.models),
        (size.fingerprints, size.models),
    ]) {
        seed_history_copies(store, dialect, table, size).await;
    }
}

/// `copies` copies of the one row `table` holds, about `over` models or checks, as `HISTORY_COPIES` describes them.
async fn seed_history_copies(
    store: &ControlStore,
    dialect: &'static AgedStoreDialect,
    (table, named, suffix, columns): (&str, &str, &str, &str),
    (copies, over): (i64, i64),
) {
    let template = only_event(store, table).await;
    let sql = HISTORY_COPIES
        .replace("{table}", table)
        .replace("{named}", named)
        .replace("{suffix}", suffix)
        .replace("{columns}", columns)
        .replace("{uuid}", dialect.uuid)
        .replace("{at}", dialect.seconds_before)
        .replace("{series}", dialect.series);
    for (first, last) in batches(1, copies) {
        seed(store, &sql, |now| {
            vec![
                Parameter::Time(now),
                Parameter::Id(template),
                Parameter::Integer(first),
                Parameter::Integer(last),
                Parameter::Integer(over),
            ]
        })
        .await;
    }
}

/// A migrated `backend` store whose `orders` location's development target holds `results` check results spread evenly over `checks` checks, `wide_1000.valid` onwards, a second apart, plus the one result of `wide_0000.valid` they are copied from, ingested through the real path. Returns the store and the location.
pub(crate) async fn check_history(
    (backend, dialect): (Backend, &'static AgedStoreDialect),
    (results, checks): (i64, i64),
) -> Option<(TestStore, Uuid)> {
    let fixture = open_test_store_with(
        backend,
        StoreHost {
            stop_over_budget: |_| false,
            ..SQLBUILD_STORE_HOST
        },
    )
    .await?;
    let store = &fixture.store;
    let (location, session_id) = seed_target(store).await;
    ingest_audit_results(
        store,
        (location, "development"),
        &batch(
            session_id,
            "audit_results",
            audit_results("wide_0000.valid", 1),
        ),
    )
    .await
    .expect("check result template");
    seed_history_copies(store, dialect, TARGET_HISTORY_TABLES[0], (results, checks)).await;
    Some((fixture, location))
}

/// One check result, one hour of table statistics and one fingerprint of about 22 KB for `scope`, ingested as the location's reader session sends them for snapshot `generation`.
async fn ingest_history_templates(
    store: &ControlStore,
    scope: (Uuid, &str),
    (session_id, generation): (Uuid, i64),
) {
    let read = |kind: &str, records: Vec<serde_json::Value>| {
        let mut batch = batch(session_id, kind, records);
        batch.generation = generation;
        batch
    };
    ingest_audit_results(
        store,
        scope,
        &read("audit_results", audit_results("wide_0000.valid", 1)),
    )
    .await
    .expect("check result template");
    let mut statistics = fixture("warehouse_statistics.json")["record"].clone();
    statistics["observed_at"] = serde_json::json!(Utc::now() - TimeDelta::hours(1));
    ingest_statistics(
        store,
        scope,
        &serde_json::from_value(
            serde_json::json!({"kind": "statistics", "session_id": session_id,
            "generation": generation, "records": [statistics]}),
        )
        .expect("statistics batch"),
    )
    .await
    .expect("statistics template");
    let mut fingerprint = fingerprints("wide_0000", 1).remove(0);
    fingerprint["metadata_json"] =
        serde_json::json!(format!("{{\"note\":\"{}\"}}", "x".repeat(22 * 1024)));
    ingest_fingerprints(store, scope, &read("fingerprints", vec![fingerprint]))
        .await
        .expect("fingerprint template");
}

/// The event id of the one row `table` holds.
async fn only_event(store: &ControlStore, table: &str) -> Uuid {
    let transaction = begin(store, TransactionMode::Read).await.expect("begin");
    let (transaction, rows) = query(
        transaction,
        &format!("SELECT event_id FROM {table}"),
        vec![],
    )
    .await
    .expect("template");
    commit(transaction).await.expect("commit");
    assert_eq!(rows.len(), 1, "{table} holds only its ingested template");
    serde_json::from_value(rows[0]["event_id"].clone()).expect("template id")
}

/// The keys of snapshot `snapshot_id`'s nodes, in order.
async fn keyed(store: &ControlStore, snapshot_id: Uuid) -> Vec<String> {
    let transaction = begin(store, TransactionMode::Read).await.expect("begin");
    let (transaction, rows) = query(
        transaction,
        "SELECT node_key FROM sqb_snapshot_nodes WHERE snapshot_id = $1",
        vec![Parameter::Id(snapshot_id)],
    )
    .await
    .expect("snapshot nodes");
    commit(transaction).await.expect("commit");
    let mut keys: Vec<String> = rows
        .iter()
        .map(|row| row["node_key"].as_str().expect("key").to_owned())
        .collect();
    // In byte order, as both backends compare the keys the run nodes are copied by.
    keys.sort();
    keys
}

/// Copies of the Recall event whose ID is `$2`, one per row of the dialect's series, each at `$1` less `i` seconds and in its invocation after it; `{uuid}` numbers each.
const EVENT_COPIES: &str = "INSERT INTO recall_events (event_id, invocation_sequence, occurred_at, \
    event_type, event_kind, severity, producer, event_schema_version, payload, invocation_id, \
    invocation_started_at, schema_version, producer_version, ingested_at, content_hash) \
    SELECT {uuid}, e.invocation_sequence + i, {at}, e.event_type, e.event_kind, e.severity, \
    e.producer, e.event_schema_version, e.payload, e.invocation_id, e.invocation_started_at, \
    e.schema_version, e.producer_version, e.ingested_at, e.content_hash \
    FROM recall_events e CROSS JOIN (SELECT i {series}) AS s WHERE e.event_id = $2";

/// A migrated `backend` store whose `orders` location reported its health as its interpreters do: `recent` sink delivery reports in the last few days among `others` Recall delivery reports, and `older` sink delivery reports from the week before. Each kind is copied from one report sent through the real path, a second apart.
pub(crate) async fn location_health_history(
    (backend, dialect): (Backend, &'static AgedStoreDialect),
    (recent, older, others): (i64, i64, i64),
) -> Option<TestStore> {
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
    let location = create_location(store, "orders", "test-owner")
        .await
        .expect("location");
    let sinks = health_template(
        store,
        location,
        LocationHealth::SinkDeliveries {
            sinks: vec![SinkDelivery {
                name: "kafka".into(),
                accepted: 10,
                delivered: 4,
                dropped: 0,
                failed: 6,
            }],
        },
    )
    .await;
    let deliveries = health_template(
        store,
        location,
        LocationHealth::RecallDelivery {
            missing: 0,
            run_log_days: None,
            since: None,
            oldest_missing_at: None,
            delivered: 1,
            incomplete: 0,
            error: None,
        },
    )
    .await;
    let sql = EVENT_COPIES
        .replace("{uuid}", dialect.uuid)
        .replace("{at}", dialect.seconds_before)
        .replace("{series}", dialect.series);
    // Each series numbers its rows after the ones before it, so every event ID differs and the recent reports stay inside the week.
    for (template, age, (first, last)) in [
        (deliveries, TimeDelta::zero(), (1, others)),
        (sinks, TimeDelta::zero(), (others + 1, others + recent - 1)),
        (
            sinks,
            TimeDelta::days(8),
            (others + recent, others + recent + older - 1),
        ),
    ] {
        for (first, last) in batches(first, last) {
            seed(store, &sql, |now| {
                vec![
                    Parameter::Time(now - age),
                    Parameter::Text(template.to_string()),
                    Parameter::Integer(first),
                    Parameter::Integer(last),
                ]
            })
            .await;
        }
    }
    Some(fixture)
}

/// The Recall event ID of `health`, reported for `location` through the real path.
async fn health_template(store: &ControlStore, location: Uuid, health: LocationHealth) -> Uuid {
    let report = LocationHealthReport {
        event_id: Uuid::now_v7(),
        session_id: Uuid::now_v7(),
        target: "development".into(),
        health,
    };
    report_location_health(store, location, &report)
        .await
        .expect("report");
    health_event(location, &report, Utc::now()).event_id
}
