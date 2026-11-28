//! Durable Recall views preserve the published execution records.

use crate::runs::models::RunStatementRecord;
use crate::store::main::begin::begin;
use crate::store::main::commit::commit;
use crate::store::main::decode_row::decode_row;
use crate::store::main::migrate_store::migrate_store;
use crate::store::main::query::query;
use crate::store::main::read_recall_view::read_recall_view;
use crate::store::models::{Parameter, TransactionMode};
use crate::warehouse_history::_helpers::run_recall::{
    RunRecallScope, invocation_filter, run_statements_in, statement_sql_in,
};
use serde_json::{Value, json};
use sqlbuild_recall::records::main::artifact_rows::artifact_rows;
use sqlbuild_recall::records::main::delivery_row::delivery_row;
use sqlbuild_recall::records::main::event_object_row::event_object_row;
use sqlbuild_recall::records::main::heartbeat_row::heartbeat_row;
use sqlbuild_recall::records::main::invocation_row::invocation_row;
use sqlbuild_recall::records::main::output_row::output_row;
use sqlbuild_recall::records::models::RecallRow;
use sqlbuild_recall::records::models::{
    ArtifactInput, DeliveryCounts, InvocationContext, OutputChunk, OutputStream, RowEnvelope,
};
use sqlbuild_recall::schema::main::scoped_statements::scoped_statements;

use crate::store::tests::helpers::{publish_recall, read_recall_events};
use crate::store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::store::tests::store_test_types::Backend;
use crate::store::tests::test_types::{RecallViewTestCase, ScopedStatementsTestCase};

#[test]
fn given_native_context_output_and_audits_when_reading_views_then_both_databases_preserve_their_meaning()
 {
    let test_cases = [
        RecallViewTestCase {
            description: "SQLite supported views",
            backend: Backend::Sqlite,
            expected_complete: 1,
        },
        RecallViewTestCase {
            description: "PostgreSQL supported views",
            backend: Backend::Postgres,
            expected_complete: 1,
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate view store");
            let envelope = RowEnvelope {
                invocation_id: "orders-output".into(),
                invocation_started_at: "2026-01-02T00:00:00Z".into(),
                producer_version: "test".into(),
            };
            let context = InvocationContext {
                command: Some("build".into()),
                selection: vec!["orders".into()],
                external_context: Some(
                    json!({"integration": {"name": "orders", "retry_number": 2}}).to_string(),
                ),
                ..InvocationContext::default()
            };
            let mut rows = vec![
                invocation_row(&envelope, &context),
                heartbeat_row(
                    &envelope,
                    ("2026-01-02T00:00:01Z", "2026-01-02T00:00:31Z"),
                    (None, None),
                    (Some("build"), None),
                ),
            ];
            for (sequence, (stream, bytes)) in [
                (OutputStream::Stdout, b"orders\x00\xff".as_slice()),
                (OutputStream::Stderr, b"warning\n".as_slice()),
                (OutputStream::Stdout, b"\xc3\x28 tail".as_slice()),
            ]
            .into_iter()
            .enumerate()
            {
                rows.push(output_row(
                    &envelope,
                    &OutputChunk {
                        sequence: sequence as u64,
                        stream,
                        occurred_at: "2026-01-02T00:00:02Z".into(),
                        data: bytes.to_vec(),
                        byte_offset: 0,
                        dropped_before: 0,
                        omitted: None,
                    },
                ));
            }
            rows.push(delivery_row(
                &envelope,
                "output",
                (
                    &DeliveryCounts {
                        accepted: 3,
                        delivered: 3,
                        ..DeliveryCounts::default()
                    },
                    true,
                ),
                "2026-01-02T00:00:03Z",
            ));
            for (event_id, event_type, payload) in [
                (
                    "orders-audit",
                    "audit_completed",
                    json!({"audit_name":"unique_orders", "violation_count": 7, "measured_value": 3.5, "target_name":"orders", "evidence_truncated": true}),
                ),
                (
                    "orders-complete",
                    "invocation_completed",
                    json!({"duration_ms": 12.75, "exit_code": 0}),
                ),
            ] {
                rows.push(event_object_row(&envelope, json!({"event_id": event_id, "event_type": event_type, "schema_version": 1, "occurred_at": "2026-01-02T00:00:03Z", "producer": "worker", "invocation_sequence": 1, "payload": payload}).as_object().expect("event object")).expect("lifecycle fact"));
            }
            // SQLBuild's own events are stored without the fields their columns hold; the view puts them back.
            let written = json!({"intent": "execute", "statement_kind": "SELECT", "affected_rows": 3, "duration_ms": 1.5, "query_id": null, "adapter": "duckdb"});
            rows.push(event_object_row(&envelope, json!({"event_id": "orders-statement", "event_type": "statement_completed", "schema_version": 1, "occurred_at": "2026-01-02T00:00:03Z", "producer": "sqlbuild", "invocation_sequence": 2, "statement_id": "orders-statement", "payload": written}).as_object().expect("event object")).expect("statement fact"));
            rows.extend(artifact_rows(
                &envelope,
                &ArtifactInput {
                    digest: "sha256:orders-display".into(),
                    kind: "sql".into(),
                    media_type: "text/plain".into(),
                    content: b"orders\x00\xff".to_vec(),
                    seen_at: envelope.invocation_started_at.clone(),
                    ref_id: "orders-statement".into(),
                    role: "input".into(),
                    statement_id: None,
                    resource_id: None,
                },
            ));
            publish_recall(store, &rows)
                .await
                .expect("write view inputs");
            let output =
                read_recall_view(store, ("output_invocations", &envelope.invocation_id), 100)
                    .await
                    .expect("output accounting");
            assert_eq!(output[0]["complete"], json!(test_case.expected_complete));
            assert_eq!(output[0]["chunks"], json!(3));
            assert_eq!(output[0]["missing_sequences"], json!(0));
            let transcript =
                read_recall_view(store, ("output_transcripts", &envelope.invocation_id), 100)
                    .await
                    .expect("binary transcript");
            assert_eq!(
                transcript[0]["stdout"],
                json!([b"orders\x00\xff".as_slice(), b"\xc3\x28 tail".as_slice()].concat())
            );
            assert_eq!(
                transcript[0]["combined"],
                json!(
                    [
                        b"orders\x00\xff".as_slice(),
                        b"warning\n".as_slice(),
                        b"\xc3\x28 tail".as_slice()
                    ]
                    .concat()
                )
            );
            let invocation = read_recall_view(store, ("invocations", &envelope.invocation_id), 100)
                .await
                .expect("invocation projection");
            assert_eq!(invocation[0]["status"], "completed");
            assert_eq!(invocation[0]["duration_ms"], json!(12.75));
            let payload = |value: &serde_json::Value| {
                value.as_str().map_or(value.clone(), |text| {
                    serde_json::from_str(text).expect("JSON payload")
                })
            };
            let events = read_recall_view(store, ("events", &envelope.invocation_id), 100)
                .await
                .expect("events view");
            let statement = events
                .iter()
                .find(|event| event["event_type"] == "statement_completed")
                .expect("statement event");
            assert_eq!(
                payload(&statement["payload"]),
                written,
                "the events view returns the payload as written"
            );
            let stored = read_recall_events(store, 0, 100)
                .await
                .expect("stored rows");
            let stored = stored
                .iter()
                .find(|row| row["event_type"] == "statement_completed")
                .expect("stored statement");
            assert_eq!(
                payload(&stored["payload"]),
                json!({"duration_ms": 1.5, "query_id": null, "adapter": "duckdb"}),
                "the table keeps real fields and fields without a column"
            );
            assert_eq!(invocation[0]["integration_retry"], json!(2));
            let audit = read_recall_view(store, ("audit_results", &envelope.invocation_id), 100)
                .await
                .expect("audit projection");
            assert_eq!(audit[0]["violation_count"], json!(7));
            assert_eq!(audit[0]["measured_value"], json!(3.5));
            assert_eq!(audit[0]["evidence_truncated"], json!(1));
            let tail = read_recall_view(store, ("output_tail", &envelope.invocation_id), 100)
                .await
                .expect("lossy output display");
            assert_eq!(
                tail.iter()
                    .find(|row| row["sequence"] == 0)
                    .expect("first chunk")["text"],
                json!("orders\u{0}\u{fffd}"),
                "{}",
                test_case.description
            );
            assert_eq!(
                tail.iter()
                    .find(|row| row["sequence"] == 2)
                    .expect("last chunk")["text"],
                json!("\u{fffd}( tail")
            );
            let artifacts = read_recall_view(store, ("artifacts", &envelope.invocation_id), 100)
                .await
                .expect("lossy artifact display");
            assert_eq!(artifacts[0]["text"], json!("orders\u{0}\u{fffd}"));
            assert_eq!(artifacts[0]["content"], json!(b"orders\x00\xff".to_vec()));
            assert_eq!(artifacts[0]["available"], json!(1));
            close_test_store(fixture).await;
        });
    }
}

/// The run's worker invocation and its nested session, beside invocations whose ids sort next to them:
/// `orders.` just before `orders/`, `orders0` at the range's end, and `orders2`, which shares the prefix.
const SCOPED_INVOCATIONS: [(&str, bool); 5] = [
    ("worker/orders", true),
    ("worker/orders/session", true),
    ("worker/orders.", false),
    ("worker/orders0", false),
    ("worker/orders2", false),
];

/// Each invocation's statements: one that finished and one still running, all on one resource id that each
/// invocation names differently.
fn scoped_statement_rows(invocation_id: &str) -> Vec<RecallRow> {
    let envelope = RowEnvelope {
        invocation_id: invocation_id.into(),
        invocation_started_at: "2026-01-02T00:00:00Z".into(),
        producer_version: "test".into(),
    };
    let named = format!("{invocation_id} orders");
    let events = [
        (
            "finished",
            "statement_started",
            1,
            json!({"intent": "execute", "statement_kind": "CREATE", "resource_name": named, "resource_kind": "model"}),
        ),
        (
            "finished",
            "statement_completed",
            2,
            json!({"row_count": 7, "duration_ms": 1.5}),
        ),
        (
            "running",
            "statement_started",
            3,
            json!({"intent": "execute", "statement_kind": "INSERT"}),
        ),
    ];
    events
        .into_iter()
        .map(|(statement, event_type, sequence, payload)| {
            let statement_id = format!("{invocation_id}#{statement}");
            event_object_row(&envelope, json!({"event_id": format!("{statement_id}-{event_type}"), "event_type": event_type, "schema_version": 1,
                "occurred_at": format!("2026-01-02T00:00:0{sequence}Z"), "producer": "sqlbuild", "invocation_sequence": sequence,
                "statement_id": statement_id, "resource_id": "resource-orders", "payload": payload})
                .as_object().expect("event object")).expect("statement fact")
        })
        .collect()
}

#[test]
fn given_runs_with_neighbouring_invocation_ids_when_reading_one_runs_statements_then_rows_match_the_view_and_use_the_invocation_index()
 {
    let test_cases = [
        ScopedStatementsTestCase {
            description: "SQLite run statements",
            backend: Backend::Sqlite,
        },
        ScopedStatementsTestCase {
            description: "PostgreSQL run statements",
            backend: Backend::Postgres,
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store)
                .await
                .expect("migrate statements store");
            let rows: Vec<RecallRow> = SCOPED_INVOCATIONS
                .iter()
                .flat_map(|(invocation_id, _)| scoped_statement_rows(invocation_id))
                .collect();
            publish_recall(store, &rows)
                .await
                .expect("publish statements");
            let scope = RunRecallScope::of_invocations(vec!["worker/orders".into()]);

            let transaction = begin(store, TransactionMode::Read).await.expect("begin");
            let (transaction, scoped) = run_statements_in(transaction, &scope, 100)
                .await
                .expect("run statements");
            // The view, filtered after its windows as the read was before, is the reference.
            let (transaction, viewed) = query(transaction,
                "SELECT invocation_id, statement_id, resource_id, resource_name, resource_kind, intent, statement_kind, purpose, query_id, \
                 started_at, ended_at, outcome, error_type, error_code, duration_ms, row_count, affected_rows, sql_available, sql_unavailable_reason \
                 FROM statements WHERE invocation_id=$1 OR invocation_id LIKE $2 ORDER BY started_at, statement_id",
                vec![Parameter::Text("worker/orders".into()), Parameter::Text("worker/orders/%".into())]).await.expect("view");
            let viewed: Vec<RunStatementRecord> = viewed
                .into_iter()
                .map(|mut row| {
                    let available =
                        row["sql_available"] == json!(1) || row["sql_available"] == json!(true);
                    row.insert("sql_available".into(), Value::Bool(available));
                    decode_row(row).expect("view row")
                })
                .collect();
            assert_eq!(scoped, viewed, "{}", test_case.description);
            let mut named: Vec<(String, Option<String>, Option<String>)> = scoped
                .iter()
                .map(|s| {
                    (
                        s.statement_id.clone(),
                        s.resource_name.clone(),
                        s.outcome.clone(),
                    )
                })
                .collect();
            named.sort();
            let mut expected: Vec<(String, Option<String>, Option<String>)> = SCOPED_INVOCATIONS
                .iter()
                .filter(|(_, ours)| *ours)
                .flat_map(|(id, _)| {
                    [
                        (
                            format!("{id}#finished"),
                            Some(format!("{id} orders")),
                            Some("completed".to_owned()),
                        ),
                        (
                            format!("{id}#running"),
                            Some(format!("{id} orders")),
                            Some("no_terminal".to_owned()),
                        ),
                    ]
                })
                .collect();
            expected.sort();
            assert_eq!(named, expected, "{}", test_case.description);

            let (transaction, outside) =
                statement_sql_in(transaction, &scope, "worker/orders0#finished")
                    .await
                    .expect("statement outside the run");
            assert_eq!(outside, None, "{}", test_case.description);
            let (transaction, inside) =
                statement_sql_in(transaction, &scope, "worker/orders/session#finished")
                    .await
                    .expect("statement inside the run");
            assert!(inside.is_some(), "{}", test_case.description);

            // Work done, not time: on SQLite every read of the events goes through the invocation index.
            let transaction = if matches!(test_case.backend, Backend::Sqlite) {
                let (filter, parameters) = invocation_filter(&scope, 1);
                let (transaction, plan) = query(
                    transaction,
                    &format!(
                        "EXPLAIN QUERY PLAN SELECT statement_id FROM ({}) AS statements",
                        scoped_statements(false, &filter)
                    ),
                    parameters,
                )
                .await
                .expect("plan");
                let reads: Vec<&str> = plan
                    .iter()
                    .filter_map(|row| row["detail"].as_str())
                    .filter(|detail| detail.contains("recall_events"))
                    .collect();
                assert!(!reads.is_empty(), "the plan reads the events");
                assert!(
                    reads
                        .iter()
                        .all(|detail| detail.starts_with("SEARCH recall_events USING")
                            && detail.contains("INDEX recall_events_invocation")),
                    "every events read uses the invocation index: {reads:?}"
                );
                transaction
            } else {
                transaction
            };
            commit(transaction).await.expect("commit");
            close_test_store(fixture).await;
        });
    }
}
