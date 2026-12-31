//! Drive a finished run and copy its Recall page by page into a target SQLite store, and count rows on both sides.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, TimeDelta, Utc};
use dagnet_server::run_process::models::RunProcessSignal;
use futures_util::{StreamExt, TryStreamExt, stream};
use sqlbuild_recall::records::main::event_object_row::event_object_row;
use sqlbuild_recall::records::models::{RecallRow, RecallValue, RowEnvelope};
use sqlbuild_recall::schema::constants::DEFAULT_PRODUCER;
use sqlbuild_recall::schema::main::table_spec::table_spec;
use sqlbuild_recall::store::main::insert_rows::insert_rows;
use sqlbuild_recall::store::main::query_store::query_store;
use sqlbuild_recall::store::models::SqliteStore;
use uuid::Uuid;

use crate::platform::models::LocationWorkClient;
use crate::run_output::models::{
    RecallBatch, RecallDeliveryCursor, RecallDeliveryPage, RecallRecord,
};
use crate::runs::models::{RunChange, SqlRunHost};
use dagnet_server::runs::main::claims::claim_id::claim_id;
use dagnet_server::runs::main::recall_delivery::listed_ranges::listed_ranges;
use dagnet_server::runs::main::recall_delivery::recall_deliveries_in::recall_deliveries_in;
use dagnet_server::runs::models::NodeOutcome;
use dagnet_server::runs::models::RecallDeliveryInvocation;
use dagnet_server::runs::models::RecallDeliveryRunsPage;
use dagnet_server::runs::models::RecallDeliveryWindow;
use dagnet_server::runs::models::RunOutcome;
use dagnet_server::runs::types::EndedRange;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter, TransactionMode};

pub(crate) const STARTED_AT: &str = "2026-01-02T03:04:05Z";

pub(crate) async fn finish(worker: &crate::worker::models::WorkerClient) {
    let started = Uuid::now_v7();
    worker
        .report(
            started,
            RunChange::NodeStarted {
                node_key: "orders".into(),
            },
        )
        .await
        .expect("node start");
    worker
        .report(
            Uuid::now_v7(),
            RunChange::NodeFinished {
                node_key: "orders".into(),
                outcome: NodeOutcome::Success,
                rows_affected: Some(7),
                table_rows: None,
                no_change_reason: None,
                error_code: None,
                skipped_because_of: None,
                error_message: None,
                phase: None,
                action: None,
                warnings: Vec::new(),
                soft_skip: false,
            },
        )
        .await
        .expect("node outcome");
    worker
        .report(
            Uuid::now_v7(),
            RunChange::Finished {
                outcome: RunOutcome::Success,
                reason: "worker complete".into(),
                reason_code: None,
                exit_code: Some(0),
                help: None,
            },
        )
        .await
        .expect("run outcome");
}

/// A lifecycle event, whose promoted fields relational stores keep only in their columns.
pub(crate) fn lifecycle_batch() -> RecallBatch {
    let event = serde_json::json!({
        "event_id": "lifecycle-event", "occurred_at": STARTED_AT,
        "event_type": "statement_completed", "schema_version": 1, "producer": DEFAULT_PRODUCER,
        "payload": {"row_count": 4, "error_code": "E001", "outcome": "success"}
    });
    let row = event_object_row(
        &envelope("lifecycle", "test"),
        event.as_object().expect("event object"),
    )
    .expect("encode event");
    RecallBatch {
        invocation_id: "lifecycle".into(),
        records: vec![RecallRecord {
            table: row.table,
            values: table_spec(row.table)
                .columns
                .iter()
                .filter_map(|column| {
                    row.value(column.name)
                        .map(|value| (column.name.to_owned(), value.clone()))
                })
                .collect(),
        }],
    }
}

pub(crate) fn envelope(invocation_id: &str, producer_version: &str) -> RowEnvelope {
    RowEnvelope {
        invocation_id: invocation_id.into(),
        invocation_started_at: STARTED_AT.into(),
        producer_version: producer_version.into(),
    }
}

/// Copy every page of one invocation; `pass` names the copy in a failure. Returns the pages read.
pub(crate) async fn copy(
    client: &LocationWorkClient,
    target: &SqliteStore,
    invocation: &RecallDeliveryInvocation,
    pass: &str,
) -> usize {
    let start: Option<Option<RecallDeliveryCursor>> = Some(None);
    stream::unfold(start, |cursor| async move {
        let after = cursor?;
        let page = client
            .recall_delivery_page("development", (&invocation.invocation_id, after))
            .await
            .expect("read page")
            .expect("held invocation");
        copy_page(target, invocation, &page, pass);
        Some(((), page.next.map(Some)))
    })
    .count()
    .await
}

/// Write one page's records into the target as one batch, which must add or match every row.
fn copy_page(
    target: &SqliteStore,
    invocation: &RecallDeliveryInvocation,
    page: &RecallDeliveryPage,
    pass: &str,
) {
    let envelope = RowEnvelope {
        invocation_id: invocation.invocation_id.clone(),
        invocation_started_at: invocation.invocation_started_at.clone(),
        producer_version: page.producer_version.clone(),
    };
    let rows: Vec<RecallRow> = page
        .records
        .iter()
        .map(|record| RecallRow::from_values(&envelope, record.table, &record.values).expect("row"))
        .collect();
    let outcome = insert_rows(target, &rows, STARTED_AT).expect("insert page");
    assert!(
        outcome.conflicts.is_empty() && outcome.failed.is_empty(),
        "copy {pass} of {}: {outcome:?}",
        invocation.invocation_id
    );
}

/// The rows of `table` that belong to the invocations in `listed`: an artifact belongs through a reference.
fn invocation_filter(table: &str, listed: &str) -> String {
    BTreeMap::from([(
        "artifacts",
        format!(
            "digest IN (SELECT digest FROM recall_artifact_refs WHERE invocation_id IN ({listed}))"
        ),
    )])
    .remove(table)
    .unwrap_or_else(|| format!("invocation_id IN ({listed})"))
}

pub(crate) fn cells(target: &SqliteStore, sql: &str) -> Vec<Vec<RecallValue>> {
    query_store(target, sql, None).expect("target query").rows
}

pub(crate) fn count(target: &SqliteStore, table: &str, ids: &[String]) -> i64 {
    let listed: Vec<String> = ids.iter().map(|id| format!("'{id}'")).collect();
    let filter = invocation_filter(table, &listed.join(", "));
    cells(
        target,
        &format!("SELECT COUNT(*) FROM recall_{table} WHERE {filter}"),
    )
    .remove(0)
    .remove(0)
    .key_text()
    .parse()
    .expect("count")
}

pub(crate) async fn server_count(store: &ControlStore, table: &str, ids: &[String]) -> i64 {
    let placeholders: Vec<String> = (1..=ids.len()).map(|index| format!("${index}")).collect();
    let filter = invocation_filter(table, &placeholders.join(", "));
    let rows = server_rows(
        store,
        &format!("SELECT COUNT(*) AS stored FROM recall_{table} WHERE {filter}"),
        ids.iter().cloned().map(Parameter::Text).collect(),
    )
    .await;
    rows[0]["stored"].as_i64().expect("count")
}

pub(crate) async fn server_invocations_rows(
    store: &ControlStore,
    ids: &[String],
) -> BTreeSet<String> {
    let placeholders: Vec<String> = (1..=ids.len()).map(|index| format!("${index}")).collect();
    server_rows(
        store,
        &format!(
            "SELECT invocation_id FROM recall_invocations WHERE invocation_id IN ({})",
            placeholders.join(", ")
        ),
        ids.iter().cloned().map(Parameter::Text).collect(),
    )
    .await
    .iter()
    .map(|row| row["invocation_id"].as_str().expect("ID").to_owned())
    .collect()
}

/// Every invocation the server holds a row of under the claim's worker namespace.
pub(crate) async fn stored_worker_invocations(
    store: &ControlStore,
    claim_id: Uuid,
) -> BTreeSet<String> {
    let namespace = format!("worker/{claim_id}");
    let mut found: BTreeSet<String> = BTreeSet::new();
    for table in [
        "invocations",
        "output",
        "events",
        "diagnostics",
        "artifact_refs",
        "heartbeats",
        "delivery",
        "conflicts",
    ] {
        found.extend(
            server_rows(
                store,
                &format!("SELECT DISTINCT invocation_id FROM recall_{table}"),
                Vec::new(),
            )
            .await
            .iter()
            .map(|row| row["invocation_id"].as_str().expect("ID").to_owned())
            .filter(|id| *id == namespace || id.starts_with(&format!("{namespace}/"))),
        );
    }
    found
}

pub(crate) async fn server_rows(
    store: &ControlStore,
    sql: &str,
    parameters: Vec<Parameter>,
) -> Vec<dagnet_store::store::types::Row> {
    let transaction = begin(store, TransactionMode::Read)
        .await
        .expect("read transaction");
    let (transaction, rows) = query(transaction, sql, parameters)
        .await
        .expect("server query");
    commit(transaction).await.expect("commit read");
    rows
}

/// Each lifecycle event's `row_count` and `error_code`, read from the payload it travelled with.
pub(crate) fn lifecycle_payload_fields(
    page: &RecallDeliveryPage,
) -> Vec<(serde_json::Value, serde_json::Value)> {
    page.records
        .iter()
        .filter_map(|record| record.values.get("payload"))
        .map(|payload| {
            let payload: serde_json::Value =
                serde_json::from_str(&payload.key_text()).expect("payload JSON");
            (payload["row_count"].clone(), payload["error_code"].clone())
        })
        .collect()
}

/// `runs` runs of `scope`'s target that ended an hour ago, each with its scheduler's claim, `rows` ordinary events and then one delivered decision, and its worker's three invocations of `rows` output lines and events each, the last without an invocations row; returns their earliest end.
pub(crate) async fn seed_ended_runs(
    store: &ControlStore,
    (location_id, snapshot_id): (Uuid, Uuid),
    (runs, rows): (usize, usize),
) -> DateTime<Utc> {
    let ended_at: DateTime<Utc> = Utc::now() - TimeDelta::hours(1);
    for _ in 0..runs {
        let run_id = Uuid::now_v7();
        let claim = claim_id(run_id).to_string();
        let mut transaction = begin(store, TransactionMode::Write).await.expect("begin");
        (transaction, _) = query(
            transaction,
            "INSERT INTO sqb_runs (run_id, location_id, target, snapshot_id, kind, origin, root_run_id, \
             requested_by, selection_json, request_json, write_set_digest, status, queued_at, ended_at, \
             node_counts_json, last_event_storage_id) VALUES ($1, $2, 'development', $3, 'job', 'manual', \
             $1, 'admin', '[]', '{}', 'digest', 'success', $4, $4, '{}', 0)",
            vec![
                Parameter::Id(run_id),
                Parameter::Id(location_id),
                Parameter::Id(snapshot_id),
                Parameter::Time(ended_at),
            ],
        )
        .await
        .expect("ended run");
        let scheduler = format!("scheduler/{run_id}");
        let worker = format!("worker/{claim}");
        let sessions = [
            (worker.clone(), true),
            (format!("{worker}/execution"), true),
            (format!("{worker}/lifecycle"), false),
        ];
        (transaction, _) = query(
            transaction,
            SEEDED_EVENT,
            vec![
                Parameter::Text(claim.clone()),
                Parameter::Text("run_claimed".into()),
                Parameter::Text(scheduler.clone()),
                Parameter::Time(STARTED_AT.parse().expect("start")),
                Parameter::Json(serde_json::json!({"claim": {"claim_id": claim}})),
            ],
        )
        .await
        .expect("claim");
        commit(transaction).await.expect("commit");
        let started = Parameter::Time(STARTED_AT.parse().expect("start"));
        for (invocation_id, _) in
            std::iter::once((scheduler.clone(), false)).chain(sessions.clone())
        {
            for sql in [SEEDED_EVENTS, SEEDED_OUTPUT] {
                seed_in_own_write(
                    store,
                    sql,
                    vec![
                        Parameter::Text(invocation_id.clone()),
                        started.clone(),
                        Parameter::Integer(i64::try_from(rows).expect("rows")),
                    ],
                )
                .await;
            }
        }
        let mut transaction = begin(store, TransactionMode::Write).await.expect("begin");
        (transaction, _) = query(
            transaction,
            SEEDED_EVENT,
            vec![
                Parameter::Text(format!("{scheduler}/decision")),
                Parameter::Text("run_node_waits".into()),
                Parameter::Text(scheduler.clone()),
                Parameter::Time(STARTED_AT.parse().expect("start")),
                Parameter::Json(serde_json::json!({})),
            ],
        )
        .await
        .expect("delivered decision");
        for (invocation_id, _) in sessions.iter().filter(|(_, header)| *header) {
            (transaction, _) = query(
                transaction,
                SEEDED_INVOCATION,
                vec![Parameter::Text(invocation_id.clone()), started.clone()],
            )
            .await
            .expect("invocations row");
        }
        commit(transaction).await.expect("commit");
    }
    ended_at
}

/// Run one bulk seeding statement in a write of its own, so seeding a heavy history never holds the writer past its budget.
async fn seed_in_own_write(store: &ControlStore, sql: &str, parameters: Vec<Parameter>) {
    let transaction = begin(store, TransactionMode::Write).await.expect("begin");
    let (transaction, _) = query(transaction, sql, parameters)
        .await
        .expect("seeded rows");
    commit(transaction).await.expect("commit");
}

/// One event `$1` of type `$2` in invocation `$3`, started at `$4`, with payload `$5`.
const SEEDED_EVENT: &str = "INSERT INTO recall_events (event_id, occurred_at, event_type, event_kind, severity, \
    producer, event_schema_version, payload, invocation_id, invocation_started_at, schema_version, \
    producer_version, ingested_at, content_hash) VALUES ($1, $4, $2, 'run', 'info', 'server', 1, $5, $3, $4, 1, \
    'test', $4, 'hash')";
/// `$3` ordinary events of invocation `$1`, started at `$2`.
const SEEDED_EVENTS: &str = "INSERT INTO recall_events (event_id, occurred_at, event_type, event_kind, severity, \
    producer, event_schema_version, payload, invocation_id, invocation_started_at, schema_version, \
    producer_version, ingested_at, content_hash) WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n \
    WHERE i < $3) SELECT $1 || '/event/' || i, $2, 'run_node_started', 'run', 'info', 'server', 1, '{}', $1, $2, \
    1, 'test', $2, 'hash' FROM n";
/// `$3` output lines of invocation `$1`, started at `$2`.
const SEEDED_OUTPUT: &str = "INSERT INTO recall_output (record_id, sequence, stream, occurred_at, data, \
    byte_offset, byte_count, dropped_before, invocation_id, invocation_started_at, schema_version, \
    producer_version, ingested_at, content_hash) WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n \
    WHERE i < $3) SELECT $1 || '/line/' || i, i, 'stdout', $2, 'line', i, 4, 0, $1, $2, 1, 'test', $2, 'hash' FROM n";
/// Invocation `$1`'s invocations row, started at `$2`.
const SEEDED_INVOCATION: &str = "INSERT INTO recall_invocations (invocation_id, invocation_started_at, \
    schema_version, producer_version, ingested_at, content_hash) VALUES ($1, $2, 1, 'test', $2, 'hash')";

/// Every page of the target's runs that ended at or after `since`, as the location reads them, with how many pages it took.
pub(crate) async fn paged_runs(
    client: &LocationWorkClient,
    since: DateTime<Utc>,
) -> Result<(Vec<RecallDeliveryInvocation>, usize), dagnet_api::api::errors::ClientError> {
    let pages: Vec<RecallDeliveryRunsPage> = stream::unfold(Some(None), |after| async move {
        let page = client
            .recall_delivery_runs("development", since, after?)
            .await;
        let next = page.as_ref().map_or(None, |page| page.next.map(Some));
        Some((page, next))
    })
    .try_collect()
    .await?;
    let count = pages.len();
    Ok((
        pages
            .into_iter()
            .flat_map(|page| page.invocations)
            .collect(),
        count,
    ))
}

/// Every invocation of the target's runs that ended at or after `since`, read page by page.
pub(crate) async fn listed_runs(
    client: &LocationWorkClient,
    since: DateTime<Utc>,
) -> Result<Vec<RecallDeliveryInvocation>, dagnet_api::api::errors::ClientError> {
    paged_runs(client, since).await.map(|(listed, _)| listed)
}

/// Every invocation a listing from `window` reads, following its pages.
pub(crate) async fn window_listing(
    store: &ControlStore,
    location_id: Uuid,
    window: RecallDeliveryWindow,
) -> Vec<RecallDeliveryInvocation> {
    let pages: Vec<RecallDeliveryRunsPage> =
        stream::unfold(Some(window.after), |after| async move {
            let paged = RecallDeliveryWindow {
                after: after?,
                ..window
            };
            let transaction = begin(store, TransactionMode::Read).await.expect("begin");
            let (transaction, page) = recall_deliveries_in::<SqlRunHost>(
                transaction,
                (location_id, "development"),
                &paged,
            )
            .await
            .expect("listing");
            commit(transaction).await.expect("commit");
            let next = page.next.map(Some);
            Some((page, next))
        })
        .collect()
        .await;
    pages
        .into_iter()
        .flat_map(|page| page.invocations)
        .collect()
}

/// The server's run log retention a day of slice listings runs under, long enough that its prune edge lies before every store's retention.
const SLICE_RUN_LOG_DAYS: u16 = 365;

/// The ends among `ends` that none of a day's listings reads, with one listing each `interval` from `day` plus `offset` and the store keeping `retention`.
pub(crate) fn unread_on_day(
    (day, offset, interval): (DateTime<Utc>, TimeDelta, TimeDelta),
    retention: TimeDelta,
    ends: &[DateTime<Utc>],
) -> Vec<DateTime<Utc>> {
    let ranges: Vec<EndedRange> = (0..TimeDelta::days(1).num_seconds() / interval.num_seconds())
        .flat_map(|pass| {
            day_listing(
                day + offset + interval * i32::try_from(pass).expect("pass"),
                retention,
            )
        })
        .collect();
    ends.iter()
        .copied()
        .filter(|end| !ranges.iter().any(|range| range_holds(range, *end)))
        .collect()
}

/// The ranges a listing at `listed_at` reads for a store keeping `retention`.
fn day_listing(listed_at: DateTime<Utc>, retention: TimeDelta) -> Vec<EndedRange> {
    listed_ranges(listed_at, listed_at - retention, Some(SLICE_RUN_LOG_DAYS))
}

/// Whether `range` holds the run end `at`.
fn range_holds((start, end): &EndedRange, at: DateTime<Utc>) -> bool {
    *start <= at && end.is_none_or(|end| at < end)
}

/// Store `events` of the claimed worker's invocation `invocation_id` in order from sequence `first`, each an event type, how many and their payload, all happening at `occurred_at` and dated from `claimed_at` as the server dates a worker's rows. Each type is one write, so a heavy invocation never holds the writer past its budget.
pub(crate) async fn seed_worker_events(
    store: &ControlStore,
    (invocation_id, claimed_at, occurred_at): (&str, DateTime<Utc>, DateTime<Utc>),
    (first, events): (usize, &[(&str, usize, &str)]),
) {
    let mut stored: i64 = i64::try_from(first).expect("first sequence");
    for (event_type, count, payload) in events {
        let count: i64 = i64::try_from(*count).expect("count");
        seed_in_own_write(
            store,
            WORKER_EVENTS,
            vec![
                Parameter::Text(invocation_id.to_owned()),
                Parameter::Integer(stored),
                Parameter::Integer(count),
                Parameter::Time(occurred_at),
                Parameter::Text((*event_type).to_owned()),
                Parameter::Time(claimed_at),
                Parameter::Json(serde_json::from_str(payload).expect("payload")),
            ],
        )
        .await;
        stored += count;
    }
}

/// `$3` events of type `$5` with payload `$7` at `$4` of worker invocation `$1`, started at `$6`, numbered on from sequence `$2`.
const WORKER_EVENTS: &str = "INSERT INTO recall_events (event_id, invocation_sequence, occurred_at, event_type, \
    event_kind, severity, producer, event_schema_version, payload, invocation_id, invocation_started_at, \
    schema_version, producer_version, ingested_at, content_hash) WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL \
    SELECT i + 1 FROM n WHERE i < $3) SELECT $1 || '/' || ($2 + i), $2 + i, $4, $5, 'invocation', 'info', \
    'sqlbuild', 2, $7, $1, $6, 1, 'test', $4, 'hash' FROM n";

/// Store `status` as run `run_id`'s, as a group stores a member it blocked.
pub(crate) async fn store_run_status(store: &ControlStore, run_id: Uuid, status: &str) {
    let transaction = begin(store, TransactionMode::Write).await.expect("begin");
    let (transaction, _) = query(
        transaction,
        "UPDATE sqb_runs SET status=$2 WHERE run_id=$1",
        vec![Parameter::Id(run_id), Parameter::Text(status.to_owned())],
    )
    .await
    .expect("run status");
    commit(transaction).await.expect("commit");
}

/// The scheduler's record that it sent the run's worker `signal`.
pub(crate) fn worker_signalled(signal: RunProcessSignal) -> RunChange {
    RunChange::WorkerSignalled {
        signal,
        at: Utc::now(),
        grace_seconds: 10,
    }
}
