//! Recall publication fixtures exercise the control store's durable append boundary.

use crate::store_migrations::main::migrate_store::migrate_store;
use crate::store_recall::main::append_recall::append_recall;
use crate::store_recall::models::RecallAppendOutcome;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter, TransactionMode};
use dagnet_store::store::types::Row;
use serde_json::json;
use sqlbuild_recall::records::main::artifact_rows::artifact_rows;
use sqlbuild_recall::records::main::event_object_row::event_object_row;
use sqlbuild_recall::records::models::{ArtifactInput, RecallRow, RowEnvelope};

/// A run's worker invocation and session, beside ids that sort next to them: `orders.`, `orders0`, `orders2`.
pub(crate) const SCOPED_INVOCATIONS: [&str; 5] = [
    "worker/orders",
    "worker/orders/session",
    "worker/orders.",
    "worker/orders0",
    "worker/orders2",
];

use crate::control_store::tests::replica_helpers::second_store;
use crate::control_store::tests::store_helpers::{close_store, close_test_store, open_test_store};
use crate::control_store::tests::store_test_types::Backend;

pub(crate) async fn publish_recall(
    store: &ControlStore,
    rows: &[RecallRow],
) -> Result<Vec<RecallAppendOutcome>, ControlError> {
    let mut transaction = begin(store, TransactionMode::Write).await?;
    let mut outcomes = Vec::with_capacity(rows.len());
    for row in rows {
        let outcome;
        (transaction, outcome) = append_recall(transaction, row).await?;
        outcomes.push(outcome);
    }
    commit(transaction).await?;
    Ok(outcomes)
}

pub(crate) async fn read_recall_events(
    store: &ControlStore,
    after: i64,
    limit: u32,
) -> Result<Vec<Row>, ControlError> {
    let transaction = begin(store, TransactionMode::Read).await?;
    let (transaction, rows) = query(
        transaction,
        "SELECT * FROM recall_events WHERE storage_id > $1 ORDER BY storage_id LIMIT $2",
        vec![
            Parameter::Integer(after),
            Parameter::Integer(i64::from(limit.min(1000))),
        ],
    )
    .await?;
    commit(transaction).await?;
    Ok(rows)
}

pub(crate) fn event(id: &str, occurred_at: &str, duration_ms: f64) -> RecallRow {
    event_object_row(&RowEnvelope { invocation_id: "orders-build".into(),
        invocation_started_at: "2026-03-01T00:30:00+01:00".into(), producer_version: "test".into() },
        json!({ "event_id": id, "event_type": "invocation_completed", "schema_version": 1,
            "occurred_at": occurred_at, "producer": "worker", "invocation_sequence": 1,
            "payload": { "duration_ms": duration_ms, "exit_code": 0, "nested": [null, true, "orders"] } })
            .as_object().expect("event object")).expect("valid lifecycle event")
}

pub(crate) async fn recall_contract(backend: Backend) -> Option<Vec<String>> {
    let fixture = open_test_store(backend).await?;
    let store = &fixture.store;
    migrate_store(store)
        .await
        .expect("migrate control and Recall schema");
    let second = second_store(store).await;
    let first = event("orders-first", "2026-03-01T00:00:00Z", 3.25);
    let first_batch = [first.clone()];
    let (left, right) = tokio::join!(
        publish_recall(store, &first_batch),
        publish_recall(&second, &first_batch)
    );
    let left = left.expect("first writer").remove(0);
    let right = right.expect("second writer").remove(0);
    assert_ne!(left.inserted, right.inserted, "exactly one writer inserts");
    assert_eq!(
        left.storage_id, right.storage_id,
        "duplicates preserve cursor"
    );
    let cursor = left.storage_id.expect("event storage cursor");
    let conflict = publish_recall(store, &[event("orders-first", "2026-03-01T00:00:00Z", 7.5)])
        .await
        .expect("record conflicting retry")
        .remove(0);
    assert!(
        conflict.conflict.is_some(),
        "different content records conflict"
    );
    let later = event("orders-later-arrival", "2026-02-01T00:00:00Z", 2.5);
    let malformed = event("orders-malformed", "2026-04-01T00:00:00Z", 1.0);
    let mut malformed = malformed;
    malformed.values.retain(|(name, _)| *name != "event_id");
    assert!(
        publish_recall(store, &[later.clone(), malformed])
            .await
            .is_err(),
        "whole malformed batch rolls back"
    );
    assert!(
        read_recall_events(store, cursor, 100)
            .await
            .expect("rolled-back page")
            .is_empty()
    );
    publish_recall(store, &[later])
        .await
        .expect("retry rolled-back event");
    let page = read_recall_events(store, cursor, 1)
        .await
        .expect("late arrival page");
    assert_eq!(page.len(), 1);
    assert_eq!(
        page[0]["event_id"], "orders-later-arrival",
        "page follows commit order, not producer time"
    );
    let rows = read_recall_events(store, 0, 100).await.expect("all events");
    assert_eq!(
        rows[0]["duration_ms"],
        json!(3.25),
        "first content wins with fractional precision"
    );
    let payload = rows[0]["payload"].as_str().map_or_else(
        || rows[0]["payload"].clone(),
        |text| serde_json::from_str(text).expect("JSON payload"),
    );
    assert_eq!(payload["nested"], json!([null, true, "orders"]));
    let artifact = ArtifactInput {
        digest: "sha256:orders".into(),
        kind: "sql".into(),
        media_type: "application/octet-stream".into(),
        content: vec![0, 255, 1, 0],
        seen_at: "2026-01-01T00:00:00Z".into(),
        ref_id: "orders".into(),
        role: "input".into(),
        statement_id: None,
        resource_id: None,
    };
    let first_artifact = artifact_rows(
        &RowEnvelope {
            invocation_id: "first-artifact".into(),
            invocation_started_at: artifact.seen_at.clone(),
            producer_version: "test".into(),
        },
        &artifact,
    );
    publish_recall(store, &first_artifact)
        .await
        .expect("first binary artifact");
    let artifact = ArtifactInput {
        seen_at: "2026-04-01T00:00:00Z".into(),
        ..artifact
    };
    let second_artifact = artifact_rows(
        &RowEnvelope {
            invocation_id: "second-artifact".into(),
            invocation_started_at: artifact.seen_at.clone(),
            producer_version: "test".into(),
        },
        &artifact,
    );
    let outcomes = publish_recall(store, &second_artifact)
        .await
        .expect("same artifact across months");
    assert!(
        !outcomes[0].inserted && outcomes[0].conflict.is_none(),
        "artifact identity is global, not partition-local"
    );
    assert!(outcomes[1].inserted, "each invocation keeps its reference");
    let ids = rows
        .iter()
        .map(|row| row["event_id"].as_str().expect("event ID").to_owned())
        .collect();
    close_store(second).await;
    close_test_store(fixture).await;
    Some(ids)
}

/// The run `worker/orders` and its session, as the view lists them.
pub(crate) const RUN_STATEMENTS: &[(&str, &str, &str)] = &[
    (
        "worker/orders#finished",
        "worker/orders orders",
        "completed",
    ),
    (
        "worker/orders#running",
        "worker/orders orders",
        "no_terminal",
    ),
    (
        "worker/orders/session#finished",
        "worker/orders/session orders",
        "completed",
    ),
    (
        "worker/orders/session#running",
        "worker/orders/session orders",
        "no_terminal",
    ),
];

/// The scheduler's record that the worker named by the run's claim ID claimed run `run_id`, keyed by that ID as the scheduler writes it.
pub(crate) fn claimed_row(run_id: uuid::Uuid) -> RecallRow {
    let claim = dagnet_server::runs::main::claims::claim_id::claim_id(run_id).to_string();
    let envelope = RowEnvelope {
        invocation_id: format!("scheduler/{run_id}"),
        invocation_started_at: "2026-01-02T00:00:00Z".into(),
        producer_version: "test".into(),
    };
    event_object_row(&envelope, json!({"event_id": claim, "event_type": "run_claimed",
        "schema_version": 1, "occurred_at": "2026-01-02T00:00:00Z", "producer": "sqlbuild", "invocation_sequence": 1,
        "payload": {"claim": {"claim_id": claim}}})
        .as_object().expect("event object")).expect("claim fact")
}

/// Each scoped invocation's statements, one finished and one running, on one resource id each names differently.
pub(crate) fn scoped_statement_rows() -> Vec<RecallRow> {
    statement_rows(&SCOPED_INVOCATIONS.map(String::from))
}

/// Each invocation's statements, one finished and one running, on one resource id each names differently.
pub(crate) fn statement_rows(invocations: &[String]) -> Vec<RecallRow> {
    invocations
        .iter()
        .flat_map(|invocation_id| {
            let envelope = RowEnvelope {
                invocation_id: invocation_id.clone(),
                invocation_started_at: "2026-01-02T00:00:00Z".into(),
                producer_version: "test".into(),
            };
            let named = format!("{invocation_id} orders");
            [
                ("finished", "statement_started", 1, json!({"intent": "execute", "statement_kind": "CREATE", "resource_name": named, "resource_kind": "model"})),
                ("finished", "statement_completed", 2, json!({"row_count": 7, "duration_ms": 1.5})),
                ("running", "statement_started", 3, json!({"intent": "execute", "statement_kind": "INSERT"})),
            ]
            .into_iter()
            .map(move |(statement, event_type, sequence, payload)| {
                let statement_id = format!("{invocation_id}#{statement}");
                event_object_row(&envelope, json!({"event_id": format!("{statement_id}-{event_type}"), "event_type": event_type,
                    "schema_version": 1, "occurred_at": format!("2026-01-02T00:00:0{sequence}Z"), "producer": "sqlbuild",
                    "invocation_sequence": sequence, "statement_id": statement_id, "resource_id": "resource-orders", "payload": payload})
                    .as_object().expect("event object")).expect("statement fact")
            })
            .collect::<Vec<_>>()
        })
        .collect()
}

/// The `running` statement of `invocation_id` completing, as its worker reports it later.
pub(crate) fn finished_running_row(invocation_id: &str) -> RecallRow {
    let envelope = RowEnvelope {
        invocation_id: invocation_id.into(),
        invocation_started_at: "2026-01-02T00:00:00Z".into(),
        producer_version: "test".into(),
    };
    let statement_id = format!("{invocation_id}#running");
    event_object_row(&envelope, json!({"event_id": format!("{statement_id}-statement_completed"), "event_type": "statement_completed",
        "schema_version": 1, "occurred_at": "2026-01-02T00:00:04Z", "producer": "sqlbuild", "invocation_sequence": 4,
        "statement_id": statement_id, "resource_id": "resource-orders", "payload": {"row_count": 3, "duration_ms": 2.5}})
        .as_object().expect("event object")).expect("statement fact")
}

/// PostgreSQL rows for `statements` statements of `worker/{run}` over 50 nested invocations, each started and completed.
pub(crate) fn large_run_sql(run: &str, statements: usize, offset: usize) -> String {
    format!(
        "INSERT INTO recall_events (event_id, invocation_sequence, occurred_at, event_type, event_kind, severity, producer, \
         event_schema_version, statement_id, resource_id, resource_name, resource_kind, intent, statement_kind, sql_digest, \
         duration_ms, payload, invocation_id, invocation_started_at, schema_version, producer_version, ingested_at, content_hash) \
         SELECT '{run}-' || (n + {offset}) || '-' || step.kind, (n + {offset}) * 2 + step.position, \
         TIMESTAMPTZ '2026-01-02 00:00:00Z' + (n + {offset}) * INTERVAL '1 second' + step.position * INTERVAL '1 millisecond', \
         step.kind, 'statement', 'info', 'sqlbuild', 1, 'worker/{run}/part-' || (n % 50) || '#' || (n + {offset}), \
         'model.shop.orders_' || (n + {offset}), CASE WHEN step.position = 0 THEN 'orders_' || (n + {offset}) END, \
         CASE WHEN step.position = 0 THEN 'model' END, 'execute', 'CREATE', md5(n::text), 1.5, '{{}}'::jsonb, \
         'worker/{run}/part-' || (n % 50), TIMESTAMPTZ '2026-01-02 00:00:00Z', 1, 'test', now(), md5('{run}' || n || step.kind) \
         FROM generate_series(1, {statements}) AS series(n), \
         (VALUES (0, 'statement_started'), (1, 'statement_completed')) AS step(position, kind) \
         ORDER BY n, step.position"
    )
}

/// The run `worker/orders`'s statements with events after `after`, at most `limit`, in a read of their own.
pub(crate) async fn read_statements(
    store: &ControlStore,
    (after, limit): (i64, u32),
) -> Vec<crate::warehouse_history::models::RunStatementRecord> {
    let scope = dagnet_server::evidence::models::RunRecallScope::of_invocations(vec![
        "worker/orders".into(),
    ]);
    let transaction = begin(store, TransactionMode::Read).await.expect("begin");
    let (transaction, records) = crate::warehouse_history::_helpers::run_recall::run_statements_in(
        transaction,
        &scope,
        (after, limit),
    )
    .await
    .expect("run statements");
    commit(transaction).await.expect("commit");
    records
}

/// Runs `sql` in a write transaction of its own, such as seeding rows or `ANALYZE`.
pub(crate) async fn execute(store: &ControlStore, sql: &str) {
    let transaction = begin(store, TransactionMode::Write).await.expect("begin");
    let (transaction, _) = query(transaction, sql, Vec::new()).await.expect(sql);
    commit(transaction).await.expect("commit");
}

/// Waits, inside PostgreSQL, until a session of `pool`'s database is blocked on a table lock, as a read held by the test is.
pub(crate) async fn until_a_read_waits_on_a_lock(pool: &sqlx_postgres::PgPool) {
    sqlx_core::query::query(
        "DO $$ BEGIN FOR attempt IN 1..1000 LOOP \
         PERFORM pg_stat_clear_snapshot(); \
         EXIT WHEN EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock'); \
         PERFORM pg_sleep(0.02); END LOOP; END $$",
    )
    .execute(pool)
    .await
    .expect("wait for a read to wait on the lock");
}

/// Vacuums and analyzes Recall events as autovacuum would, so plans do not depend on whether it ran yet.
pub(crate) async fn settle_recall_events(store: &ControlStore) {
    let ControlStore::Postgres(dagnet_store::store::models::PostgresStore { pool, .. }) = store
    else {
        return;
    };
    sqlx_core::query::query("VACUUM ANALYZE recall_events")
        .execute(pool)
        .await
        .expect("vacuum recall events");
}

/// The Recall table rows PostgreSQL read to answer `sql`: each scan's returned and filtered rows times its loops.
pub(crate) async fn rows_read(store: &ControlStore, sql: &str, parameters: Vec<Parameter>) -> f64 {
    let transaction = begin(store, TransactionMode::Read).await.expect("begin");
    let (transaction, rows) = query(
        transaction,
        &format!("EXPLAIN (ANALYZE, FORMAT JSON) {sql}"),
        parameters,
    )
    .await
    .expect("explain");
    commit(transaction).await.expect("commit");
    let plan = &rows[0]["QUERY PLAN"];
    let plan: serde_json::Value = plan.as_str().map_or_else(
        || plan.clone(),
        |text| serde_json::from_str(text).expect("plan JSON"),
    );
    scanned(&plan[0]["Plan"])
}

/// The Recall events tables PostgreSQL would read whole to answer `sql`: each sequential scan's table.
pub(crate) async fn whole_scans(
    store: &ControlStore,
    sql: &str,
    parameters: Vec<Parameter>,
) -> Vec<String> {
    let transaction = begin(store, TransactionMode::Read).await.expect("begin");
    let (transaction, rows) = query(
        transaction,
        &format!("EXPLAIN (FORMAT JSON) {sql}"),
        parameters,
    )
    .await
    .expect("explain");
    commit(transaction).await.expect("commit");
    let plan = &rows[0]["QUERY PLAN"];
    let plan: serde_json::Value = plan.as_str().map_or_else(
        || plan.clone(),
        |text| serde_json::from_str(text).expect("plan JSON"),
    );
    fn plan_nodes(node: &serde_json::Value) -> Vec<&serde_json::Value> {
        let children = node["Plans"].as_array().into_iter().flatten();
        std::iter::once(node)
            .chain(children.flat_map(plan_nodes))
            .collect()
    }
    plan_nodes(&plan[0]["Plan"])
        .into_iter()
        .filter(|node| node["Node Type"] == "Seq Scan" && node["Relation Name"] == "recall_events")
        .map(|_| "recall_events".to_owned())
        .collect()
}

fn scanned(node: &serde_json::Value) -> f64 {
    let number = |key: &str| node[key].as_f64().unwrap_or(0.0);
    let own = node["Relation Name"]
        .as_str()
        .filter(|table| table.starts_with("recall_"))
        .map_or(0.0, |_| {
            (number("Actual Rows")
                + number("Rows Removed by Filter")
                + number("Rows Removed by Index Recheck"))
                * number("Actual Loops")
        });
    own + node["Plans"]
        .as_array()
        .map_or(0.0, |plans| plans.iter().map(scanned).sum())
}
