//! Drive a finished run and copy its Recall page by page into a target SQLite store, and count rows on both sides.

use std::collections::{BTreeMap, BTreeSet};

use futures_util::{StreamExt, stream};
use sqlbuild_recall::records::main::event_object_row::event_object_row;
use sqlbuild_recall::records::models::{RecallRow, RecallValue, RowEnvelope};
use sqlbuild_recall::schema::constants::DEFAULT_PRODUCER;
use sqlbuild_recall::schema::main::table_spec::table_spec;
use sqlbuild_recall::store::main::insert_rows::insert_rows;
use sqlbuild_recall::store::main::query_store::query_store;
use sqlbuild_recall::store::models::SqliteStore;
use uuid::Uuid;

use crate::platform::models::LocationWorkClient;
use crate::run_core::runs::models::NodeOutcome;
use crate::run_core::runs::models::RecallDeliveryInvocation;
use crate::run_output::models::{
    RecallBatch, RecallDeliveryCursor, RecallDeliveryPage, RecallRecord,
};
use crate::runs::models::RunChange;
use dagnet_server::runs::models::RunOutcome;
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
