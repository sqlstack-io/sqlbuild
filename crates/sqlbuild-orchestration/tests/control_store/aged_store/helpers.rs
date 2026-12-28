//! An aged control store: months of Recall history, server requests and plans, nearly all of it outside what a background statement deletes, so a statement that reads it shows its cost.

use chrono::{DateTime, TimeDelta, Utc};
use dagnet_server::platform::constants::{
    LOCATION_RETENTION_DAYS, SENSOR_EVALUATION_RETENTION_DAYS,
};
use dagnet_server::platform::testing::location_history_pages;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter, StoreHost, TransactionMode};
use dagnet_store::store::testing::writer_turn_so_far;

use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::constants::SQLBUILD_STORE_HOST;
use crate::control_store::tests::aged_store::test_types::{
    AgedStore, AgedStoreDialect, PagedDeletion, RetentionCost, RowsLeftCount, StatementCost,
};
use crate::control_store::tests::store_helpers::{
    close_test_store, costliest_writer_turn, open_test_store_with,
};
use crate::control_store::tests::store_test_types::Backend;
use crate::health::models::ServerRequestRetention;
use crate::platform::_helpers::maintenance::retention::{PAGED_RETENTION, page_deletion, retain};
use crate::runs::tests::helpers::snapshot;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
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
const HISTORY_RELATIONS: [&str; 9] = [
    "recall_events",
    "recall_server_requests",
    "sqb_location_work",
    "w",
    "sqb_plan_diffs",
    "d",
    "sqb_sensor_evaluation_events",
    "e",
    "later",
];

/// History events per history server request and per completed plan: a store holds far fewer of either than events.
const PLANS_PER_EVENT: i64 = 5;

/// SQLite numbers rows `$3` to `$4` with a recursive query, reads a plan with EXPLAIN QUERY PLAN, and counts the work a statement does in VM steps.
pub(crate) const SQLITE_AGED_STORE: AgedStoreDialect = AgedStoreDialect {
    series: "FROM (WITH RECURSIVE n(i) AS (SELECT $3 UNION ALL SELECT i + 1 FROM n WHERE i < $4) \
        SELECT i FROM n)",
    uuid: "printf('00000000-0000-0000-0000-%012x', i)",
    explain: "EXPLAIN QUERY PLAN",
    plan_column: "detail",
    node_separator: "\n->",
};

/// PostgreSQL numbers rows `$3` to `$4` with generate_series, and reads a plan and the buffers a statement touches with EXPLAIN ANALYZE.
pub(crate) const POSTGRES_AGED_STORE: AgedStoreDialect = AgedStoreDialect {
    series: "FROM generate_series(CAST($3 AS BIGINT), CAST($4 AS BIGINT)) AS i",
    uuid: "CAST(lpad(to_hex(i), 32, '0') AS UUID)",
    explain: "EXPLAIN (ANALYZE, BUFFERS)",
    plan_column: "QUERY PLAN",
    node_separator: "\n",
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
    let history_sql = format!("{HISTORY_EVENTS} {}", dialect.series);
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
    let expired_sql = format!("{EXPIRED_EVENTS} {}", dialect.series);
    for (days, event_type) in [(3, "platform_heartbeat"), (31, "platform_tick_overdue")] {
        seed(store, &expired_sql, |now| {
            vec![
                Parameter::Time(now - TimeDelta::days(days)),
                Parameter::Time(now - TimeDelta::days(days)),
                Parameter::Integer(1),
                Parameter::Integer(expired),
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
    const EVENTS: &str = "SELECT COUNT(*) AS left FROM recall_events WHERE event_id LIKE $1";
    const REQUESTS: &str =
        "SELECT COUNT(*) AS left FROM recall_server_requests WHERE request_id LIKE $1";
    [
        (EVENTS, |_| Parameter::Text("expired-%".to_owned())),
        (EVENTS, |_| Parameter::Text("history-%".to_owned())),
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

/// The last of `deletions` deleting one page, after the ones before it each delete theirs as a pass does, in a transaction rolled back so the retention pass after it still finds every expired row: the buffers its PostgreSQL plan touched and the VM steps SQLite took for it alone, with each node of its plan that reads a history table whole.
async fn statement_cost(
    store: &ControlStore,
    dialect: &AgedStoreDialect,
    deletions: &[PagedDeletion],
) -> StatementCost {
    let (measured, earlier) = deletions.split_last().expect("a deletion to measure");
    let ((buffers, steps, scans), _) = costliest_writer_turn(async {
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
        let (transaction, plan) = query(
            transaction,
            &format!("{} {}", dialect.explain, measured.sql),
            parameters(measured),
        )
        .await
        .expect("explain");
        let before = writer_turn_so_far().expect("counted writer turn").now.1;
        let (transaction, _) = query(transaction, &measured.sql, parameters(measured))
            .await
            .expect("delete a page");
        let steps = writer_turn_so_far().expect("counted writer turn").now.1 - before;
        drop(transaction);
        let lines: Vec<&str> = plan
            .iter()
            .filter_map(|row| row[dialect.plan_column].as_str())
            .collect();
        (
            plan_buffers(&lines),
            steps,
            full_scans(&lines.join(dialect.node_separator)),
        )
    })
    .await;
    StatementCost {
        name: measured.name,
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

/// Each node of `plan` that reads a history table whole: a sequential scan, a SQLite SCAN, or an index scan with no index condition, which walks the index end to end. Each node runs from its `->` to the next. PostgreSQL names the table a node scans after ` on `; SQLite names its alias after `SCAN `.
fn full_scans(plan: &str) -> Vec<String> {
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
            HISTORY_RELATIONS.contains(&scanned)
        })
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
