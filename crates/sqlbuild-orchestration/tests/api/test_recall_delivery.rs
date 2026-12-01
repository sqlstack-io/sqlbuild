//! A location copies a finished server run's Recall into its target's store through its scoped reads, completely and repeatably.

use std::collections::{BTreeMap, BTreeSet};

use chrono::Utc;
use sqlbuild_core::lifecycle_events::constants::DEFAULT_PRODUCER;
use sqlbuild_recall::records::main::event_object_row::event_object_row;
use sqlbuild_recall::records::models::{RecallRow, RecallValue, RowEnvelope};
use sqlbuild_recall::schema::main::table_spec::table_spec;
use sqlbuild_recall::store::main::delivered_invocations::delivered_invocations;
use sqlbuild_recall::store::main::ensure_sqlite_schema::ensure_sqlite_schema;
use sqlbuild_recall::store::main::insert_rows::insert_rows;
use sqlbuild_recall::store::main::open_sqlite_store::open_sqlite_store;
use sqlbuild_recall::store::main::query_store::query_store;
use sqlbuild_recall::store::models::{OpenMode, SqliteStore};
use uuid::Uuid;

use crate::credentials::main::tokens::issue_token::issue_token;
use crate::credentials::models::{AuditContext, CredentialScope};
use crate::platform::main::work::connect_location_work::connect_location_work;
use crate::platform::models::LocationWorkClient;
use crate::runs::main::execution::change_run::change_run;
use crate::runs::main::execution::claim_next_run::claim_next_run;
use crate::runs::models::{
    NodeOutcome, RecallBatch, RecallDeliveryInvocation, RecallRecord, RunAuthority, RunChange,
    RunChangeRequest, RunOutcome,
};
use crate::scheduler::tests::contracts::helpers::{acquire_lease, hold_lease};
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store::main::migrate_store::migrate_store;
use crate::store::main::query::query;
use crate::store::main::{begin::begin, commit::commit};
use crate::store::models::{ControlStore, Parameter, TransactionMode};
use crate::worker::main::connect_worker::connect_worker;
use crate::worker::main::start_worker::start_worker;

use crate::api::tests::helpers::{start_api, stop_api};
use crate::api::tests::recall_helpers::recall_contract;
use crate::api::tests::test_types::RecallDeliveryTestCase;
use crate::credentials::tests::location_helpers::create_location;
use crate::runs::tests::helpers::{queue, request, snapshot};
use crate::store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::store::tests::store_test_types::Backend;

const STARTED_AT: &str = "2026-01-02T03:04:05Z";

#[test]
fn given_a_finished_server_run_when_its_location_copies_its_recall_then_the_target_store_holds_it_once()
 {
    let test_cases = [
        RecallDeliveryTestCase {
            description: "SQLite control store",
            backend: Backend::Sqlite,
        },
        RecallDeliveryTestCase {
            description: "PostgreSQL control store",
            backend: Backend::Postgres,
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let location = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            let other = create_location(store, "inventory", "test-admin")
                .await
                .expect("other location");
            let baseline = snapshot(location);
            let publication = publish_snapshot(store, &baseline).await.expect("publish");
            queue(
                store,
                &request((location, publication.snapshot_id), 1, 0, &["orders"]),
            )
            .await;
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("acquire")
                .expect("leader");
            let holder = hold_lease(store, &lease);
            let claim = claim_next_run(store, &lease, &BTreeMap::new(), None)
                .await
                .expect("claim")
                .expect("work");
            let identity = (claim.request.run_id, claim.claim_id);
            let issue = |scope| async move {
                issue_token(
                    store,
                    &AuditContext {
                        actor: "test-admin".into(),
                        granting_role: "admin".into(),
                        request_id: Uuid::now_v7(),
                        ip_address: None,
                    },
                    scope,
                    Utc::now() + chrono::Duration::hours(1),
                )
                .await
                .expect("token")
                .bearer
            };
            let worker_bearer = issue(CredentialScope::Run {
                run_id: identity.0,
                claim_id: identity.1,
            })
            .await;
            let location_bearer = issue(CredentialScope::Location {
                location_id: location,
            })
            .await;
            let other_bearer = issue(CredentialScope::Location { location_id: other }).await;
            let api = start_api(store).await;
            let worker = connect_worker(&api.url, &worker_bearer, identity).expect("worker client");
            let client = connect_location_work((&api.url, &location_bearer), location)
                .expect("location client");
            let foreign = connect_location_work((&api.url, &other_bearer), other)
                .expect("other location client");
            change_run(
                store,
                RunAuthority::Scheduler(&lease),
                &RunChangeRequest {
                    event_id: Uuid::now_v7(),
                    run_id: identity.0,
                    claim_id: Some(identity.1),
                    change: RunChange::Launched { container_id: None },
                },
            )
            .await
            .expect("record process launch");
            start_worker(&worker, &baseline)
                .await
                .expect("verified start");
            recall_contract(store, &worker, identity.1).await;
            worker
                .publish_recall(&lifecycle_batch())
                .await
                .expect("publish a lifecycle event");
            let since = Utc::now() - chrono::Duration::days(1);
            let execution = format!("worker/{}/execution", identity.1);
            assert!(
                client
                    .recall_deliveries("development", since)
                    .await
                    .expect("list while running")
                    .is_empty(),
                "{}: a running run's Recall waits until it finishes",
                test_case.description
            );
            assert!(
                client
                    .recall_delivery_page("development", (&execution, None))
                    .await
                    .expect("page while running")
                    .is_none(),
                "{}",
                test_case.description
            );
            finish(&worker).await;

            let listed = client
                .recall_deliveries("development", since)
                .await
                .expect("list finished run");
            let ids: Vec<String> = listed
                .iter()
                .map(|invocation| invocation.invocation_id.clone())
                .collect();
            assert_eq!(
                ids.iter().cloned().collect::<BTreeSet<String>>(),
                stored_worker_invocations(store, identity.1).await,
                "{}: every worker invocation the server holds is listed once",
                test_case.description
            );
            assert!(ids.contains(&execution), "{}", test_case.description);
            assert!(
                listed
                    .iter()
                    .all(|invocation| invocation.run_id == identity.0),
                "{}",
                test_case.description
            );
            assert!(
                client
                    .recall_deliveries("development", Utc::now() + chrono::Duration::hours(1))
                    .await
                    .expect("list after the window")
                    .is_empty(),
                "{}: runs that ended before the window are left out",
                test_case.description
            );
            for (reader, target) in [(&foreign, "development"), (&client, "validation")] {
                assert!(
                    reader
                        .recall_delivery_page(target, (&execution, None))
                        .await
                        .expect("scoped page")
                        .is_none(),
                    "{}: another location or target cannot read the invocation",
                    test_case.description
                );
            }

            let lifecycle = format!("worker/{}/lifecycle", identity.1);
            let page = client
                .recall_delivery_page("development", (&lifecycle, None))
                .await
                .expect("lifecycle page")
                .expect("held invocation");
            let payloads: Vec<serde_json::Value> = page
                .records
                .iter()
                .filter_map(|record| match record.values.get("payload") {
                    Some(RecallValue::Text(payload)) => serde_json::from_str(payload).ok(),
                    _ => None,
                })
                .collect();
            assert_eq!(
                payloads
                    .iter()
                    .map(|payload| (payload["row_count"].clone(), payload["error_code"].clone()))
                    .collect::<Vec<_>>(),
                vec![(serde_json::json!(4), serde_json::json!("E001"))],
                "{}: a lifecycle event's payload travels whole, with the fields the server keeps only in columns",
                test_case.description
            );
            let directory = tempfile::tempdir().expect("target directory");
            let target =
                open_sqlite_store(&directory.path().join("recall.db"), OpenMode::ReadWrite)
                    .expect("target store");
            ensure_sqlite_schema(&target, &envelope("setup", ""), STARTED_AT)
                .expect("target schema");
            let mut pages: usize = 0;
            for invocation in &listed {
                pages += copy(&client, &target, invocation, true).await;
            }
            assert!(
                pages > listed.len(),
                "{}: a large invocation spans several pages",
                test_case.description
            );
            assert_eq!(
                delivered_invocations(&target, &ids).expect("delivered"),
                server_invocations_rows(store, &ids).await,
                "{}: the target holds the invocations row of each invocation that has one",
                test_case.description
            );
            assert_eq!(
                cells(
                    &target,
                    &format!(
                        "SELECT duration_ms, row_count FROM events WHERE invocation_id='{execution}'"
                    )
                ),
                vec![vec![RecallValue::Real(12.75), RecallValue::Integer(9)]],
                "{}: promoted event fields read as the worker wrote them",
                test_case.description
            );
            for table in ["output", "events", "artifacts"] {
                assert_eq!(
                    count(&target, table, &ids),
                    server_count(store, table, &ids).await,
                    "{}: every {table} row arrives",
                    test_case.description
                );
            }
            for invocation in &listed {
                copy(&client, &target, invocation, false).await;
            }
            assert_eq!(
                count(&target, "events", &ids),
                server_count(store, "events", &ids).await,
                "{}: a second copy adds nothing",
                test_case.description
            );
            stop_api(api).await;
            holder.abort();
            close_test_store(fixture).await;
        });
    }
}

async fn finish(worker: &crate::worker::models::WorkerClient) {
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
                exit_code: Some(0),
            },
        )
        .await
        .expect("run outcome");
}

/// A lifecycle event, whose promoted fields relational stores keep only in their columns.
fn lifecycle_batch() -> RecallBatch {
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

fn envelope(invocation_id: &str, producer_version: &str) -> RowEnvelope {
    RowEnvelope {
        invocation_id: invocation_id.into(),
        invocation_started_at: STARTED_AT.into(),
        producer_version: producer_version.into(),
    }
}

/// Copy every page of one invocation; `first` says whether its rows are new to the target. Returns the pages read.
async fn copy(
    client: &LocationWorkClient,
    target: &SqliteStore,
    invocation: &RecallDeliveryInvocation,
    first: bool,
) -> usize {
    let mut after = None;
    let mut pages: usize = 0;
    loop {
        let page = client
            .recall_delivery_page("development", (&invocation.invocation_id, after))
            .await
            .expect("read page")
            .expect("held invocation");
        pages += 1;
        let envelope = RowEnvelope {
            invocation_id: invocation.invocation_id.clone(),
            invocation_started_at: invocation.invocation_started_at.clone(),
            producer_version: page.producer_version.clone(),
        };
        let rows: Vec<RecallRow> = page
            .records
            .iter()
            .map(|record| {
                RecallRow::from_values(&envelope, record.table, &record.values).expect("row")
            })
            .collect();
        let outcome = insert_rows(target, &rows, STARTED_AT).expect("insert page");
        assert!(
            outcome.conflicts.is_empty() && outcome.failed.is_empty(),
            "copy {} of {}: {outcome:?}",
            if first { "one" } else { "two" },
            invocation.invocation_id
        );
        match page.next {
            Some(next) => after = Some(next),
            None => return pages,
        }
    }
}

fn cells(target: &SqliteStore, sql: &str) -> Vec<Vec<RecallValue>> {
    query_store(target, sql, None).expect("target query").rows
}

fn count(target: &SqliteStore, table: &str, ids: &[String]) -> i64 {
    let listed: Vec<String> = ids.iter().map(|id| format!("'{id}'")).collect();
    let filter = if table == "artifacts" {
        format!(
            "digest IN (SELECT digest FROM recall_artifact_refs WHERE invocation_id IN ({}))",
            listed.join(", ")
        )
    } else {
        format!("invocation_id IN ({})", listed.join(", "))
    };
    match cells(
        target,
        &format!("SELECT COUNT(*) FROM recall_{table} WHERE {filter}"),
    )
    .remove(0)
    .remove(0)
    {
        RecallValue::Integer(count) => count,
        other => panic!("count is {other:?}"),
    }
}

async fn server_count(store: &ControlStore, table: &str, ids: &[String]) -> i64 {
    let placeholders: Vec<String> = (1..=ids.len()).map(|index| format!("${index}")).collect();
    let filter = if table == "artifacts" {
        format!(
            "digest IN (SELECT digest FROM recall_artifact_refs WHERE invocation_id IN ({}))",
            placeholders.join(", ")
        )
    } else {
        format!("invocation_id IN ({})", placeholders.join(", "))
    };
    let rows = server_rows(
        store,
        &format!("SELECT COUNT(*) AS stored FROM recall_{table} WHERE {filter}"),
        ids.iter().cloned().map(Parameter::Text).collect(),
    )
    .await;
    rows[0]["stored"].as_i64().expect("count")
}

async fn server_invocations_rows(store: &ControlStore, ids: &[String]) -> BTreeSet<String> {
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
async fn stored_worker_invocations(store: &ControlStore, claim_id: Uuid) -> BTreeSet<String> {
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
        for row in server_rows(
            store,
            &format!("SELECT DISTINCT invocation_id FROM recall_{table}"),
            Vec::new(),
        )
        .await
        {
            let id = row["invocation_id"].as_str().expect("ID");
            if id == namespace || id.starts_with(&format!("{namespace}/")) {
                found.insert(id.to_owned());
            }
        }
    }
    found
}

async fn server_rows(
    store: &ControlStore,
    sql: &str,
    parameters: Vec<Parameter>,
) -> Vec<crate::store::types::Row> {
    let transaction = begin(store, TransactionMode::Read)
        .await
        .expect("read transaction");
    let (transaction, rows) = query(transaction, sql, parameters)
        .await
        .expect("server query");
    commit(transaction).await.expect("commit read");
    rows
}
