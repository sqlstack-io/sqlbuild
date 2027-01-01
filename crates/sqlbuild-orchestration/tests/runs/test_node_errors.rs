//! A failed node's error text and its warnings are redacted and bounded once a worker reports them, and only evidence on that node reads them; the run's nodes give only how many warnings each has.

use crate::authorization::models::Action;
use crate::runs::models::SqlRunHost;
use std::collections::BTreeMap;

use serde_json::json;
use uuid::Uuid;

use crate::authorization::tests::role_helpers::{credentials, orders_grant, role_fixture};
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::models::RunChangeRequest;
use crate::runs::tests::helpers::{queue, request, rows, snapshot};
use crate::runs::tests::test_types::RunNodeErrorTestCase;
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::runs::main::execution::change_run::change_run;
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use dagnet_server::runs::main::lifecycle::list_run_nodes::list_run_nodes;
use dagnet_server::runs::main::person::read_person_run_node_errors::read_person_run_node_errors;
use dagnet_server::runs::models::RunAuthority;
use dagnet_server::runs::models::{RunNodeErrorKey, RunNodeErrorRead};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::Parameter;

const EXPECTED_MESSAGE: &str = "Conversion Error: could not convert 'n/a' to INT32 \
     (password=[REDACTED], url=postgres://orders:[REDACTED]@warehouse.example.test/orders, \
     cut 'postgres://orders:[REDACTED] by the warehouse, port http://warehouse.example.test:8080/health) ";

#[test]
fn given_a_failed_node_when_people_read_its_error_then_only_evidence_on_that_node_sees_redacted_bounded_text()
 {
    let test_cases = [
        RunNodeErrorTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_message: EXPECTED_MESSAGE,
        },
        RunNodeErrorTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_message: EXPECTED_MESSAGE,
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let roles = role_fixture(store).await;
            let mut input = snapshot(roles.location_id);
            input.generation = 2;
            input.documents.insert(
                "roles".into(),
                json!({"orders_support": {"description": "Answer order questions",
                    "grants": [orders_grant(json!(["view", "view.evidence"]), &["orders"])]}}),
            );
            input
                .nodes
                .get_mut("orders")
                .expect("orders node")
                .definition =
                json!({"materialization": "table", "path": "sql\\models\\orders.sql"});
            let published = publish_snapshot(store, &input).await.expect("publish");
            queue(
                store,
                &request(
                    (roles.location_id, published.snapshot_id),
                    1,
                    1,
                    &["customers", "orders"],
                ),
            )
            .await;
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let claim = claim_next_run::<SqlRunHost>(store, &lease, &BTreeMap::new(), None)
                .await
                .expect("claim")
                .expect("queued run");
            let run_id = claim.request.run_id;
            let raw = format!(
                "Conversion Error: could not convert 'n/a' to INT32 (password=orders-db-pass, \
                 url=postgres://orders:orders-db-pass@warehouse.example.test/orders, \
                 cut 'postgres://orders:orders-d... by the warehouse, port http://warehouse.example.test:8080/health) {}",
                "x".repeat(3000)
            );
            for change in [
                json!({"kind": "started"}),
                json!({"kind": "node_finished", "node_key": "orders", "outcome": "failed",
                    "rows_affected": null, "error_code": "T002", "skipped_because_of": null,
                    "error_message": raw, "warnings": [
                        "AUTOMATIC START CAPPED: password=orders-db-pass",
                        "no batches to process",
                        "AUTOMATIC START CAPPED: password=orders-db-pass"]}),
                json!({"kind": "node_finished", "node_key": "customers", "outcome": "skipped",
                    "rows_affected": null, "error_code": null, "skipped_because_of": "orders"}),
            ] {
                let reported: RunChangeRequest = serde_json::from_value(json!({
                    "event_id": Uuid::now_v7(), "run_id": run_id,
                    "claim_id": claim.claim_id, "change": change,
                }))
                .expect("a worker's report body");
                change_run::<SqlRunHost>(
                    store,
                    RunAuthority::RunProcess {
                        run_id,
                        claim_id: claim.claim_id,
                    },
                    &reported,
                )
                .await
                .expect("worker report");
            }
            let member = (&roles.context, roles.member_id);
            let location = roles.location_id;
            let unknown_run = Uuid::from_u128(9);
            let keys: Vec<RunNodeErrorKey> = [
                (run_id, "orders"),
                (run_id, "customers"),
                (run_id, "products"),
                (unknown_run, "orders"),
            ]
            .into_iter()
            .map(|(run_id, node)| RunNodeErrorKey {
                run_id,
                node_key: node.into(),
            })
            .collect();
            let read = |who, keys| {
                read_person_run_node_errors::<Action, SqlRunHost>(
                    store,
                    (who, DefaultRole::None),
                    ((location, "development"), Action::ViewEvidence),
                    keys,
                )
            };
            let administrator = (&roles.context, credentials(&roles.administrator));
            let outcomes = |reads: Vec<RunNodeErrorRead>| {
                reads
                    .into_iter()
                    .map(|read| {
                        (
                            read.run_id,
                            read.node_key,
                            read.error.is_some(),
                            read.refusal.is_some(),
                        )
                    })
                    .collect::<Vec<_>>()
            };
            let reads = read(member, &keys[..2]).await.expect("one read for both");
            let error = reads[0].error.clone().expect("orders ran");
            assert_eq!(
                outcomes(reads),
                vec![
                    (run_id, "orders".into(), true, false),
                    (run_id, "customers".into(), false, true),
                ],
                "{}: in the order asked, evidence on orders reads it and customers is refused on its own entry",
                test_case.description
            );
            assert_eq!(
                outcomes(
                    read(administrator, &keys[2..])
                        .await
                        .expect("administrator")
                ),
                vec![
                    (run_id, "products".into(), false, false),
                    (unknown_run, "orders".into(), false, false),
                ],
                "{}: a node outside the run and an unknown run are neither read nor refused",
                test_case.description
            );
            let message = error.message.expect("reported message");
            assert_eq!(
                (
                    error.error_code.as_deref(),
                    error.path.as_deref(),
                    message.chars().count()
                ),
                (Some("T002"), Some("sql/models/orders.sql"), 2000),
                "{}: code, a portable path, and the bound",
                test_case.description
            );
            assert!(
                message.starts_with(test_case.expected_message) && message.ends_with('…'),
                "{}: secrets are redacted before the cut: {message}",
                test_case.description
            );
            assert_eq!(
                error.warnings,
                [
                    "AUTOMATIC START CAPPED: password=[REDACTED]",
                    "no batches to process"
                ],
                "{}: warnings are redacted and a repeat is kept once",
                test_case.description
            );
            let counts: Vec<(String, i64)> = list_run_nodes::<SqlRunHost>(store, run_id)
                .await
                .expect("run nodes")
                .into_iter()
                .map(|node| (node.node_key, node.warning_count))
                .collect();
            assert_eq!(
                counts,
                [("customers".to_owned(), 0), ("orders".to_owned(), 2)],
                "{}: the run's nodes count warnings without their text",
                test_case.description
            );
            let skipped = read(administrator, &keys[1..2])
                .await
                .expect("administrator")
                .remove(0)
                .error
                .expect("customers was selected");
            assert_eq!(
                (skipped.message, skipped.path, skipped.warnings.len()),
                (None, None, 0),
                "{}: no reported text and no published path",
                test_case.description
            );
            let too_many = vec![keys[0].clone(); 101];
            assert!(
                matches!(
                    read(administrator, &too_many).await,
                    Err(ControlError::Invalid(_))
                ) && matches!(
                    read(administrator, &[]).await,
                    Err(ControlError::Invalid(_))
                ),
                "{}: one read asks for 1 to 100 nodes",
                test_case.description
            );
            let stored = rows(
                store,
                "SELECT payload FROM recall_events WHERE invocation_id=$1 AND event_type='run_node_finished'",
                vec![Parameter::Text(format!("scheduler/{run_id}"))],
            )
            .await;
            assert!(
                stored.len() == 2
                    && stored
                        .iter()
                        .all(|row| !row.to_string().contains("orders-d")),
                "{}: the stored fact never held the secret",
                test_case.description
            );
            let audited = rows(
                store,
                "SELECT action, count(*) AS reads FROM sqb_security_audit \
                 WHERE action IN ('error.read','authorization.denied') GROUP BY action ORDER BY action",
                vec![],
            )
            .await;
            assert_eq!(
                audited
                    .iter()
                    .map(|row| (
                        row["action"].as_str().unwrap_or_default(),
                        row["reads"].as_i64()
                    ))
                    .collect::<Vec<_>>(),
                vec![("authorization.denied", Some(1)), ("error.read", Some(4))],
                "{}: every node is audited on its own, allowed or refused; an over-long read audits nothing",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_nul_in_a_failed_nodes_error_when_reported_then_its_failure_and_message_are_recorded() {
    let test_cases = [
        RunNodeErrorTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_message: "refused order 17",
        },
        RunNodeErrorTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_message: "refused order 17",
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let roles = role_fixture(store).await;
            let mut input = snapshot(roles.location_id);
            input.generation = 2;
            let published = publish_snapshot(store, &input).await.expect("publish");
            queue(
                store,
                &request(
                    (roles.location_id, published.snapshot_id),
                    1,
                    1,
                    &["orders"],
                ),
            )
            .await;
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let claim = claim_next_run::<SqlRunHost>(store, &lease, &BTreeMap::new(), None)
                .await
                .expect("claim")
                .expect("queued run");
            let run_id = claim.request.run_id;
            for change in [
                json!({"kind": "started"}),
                json!({"kind": "node_finished", "node_key": "orders", "outcome": "failed",
                    "rows_affected": null, "error_code": "X000", "skipped_because_of": null,
                    "error_message": "refused \0order 17"}),
            ] {
                let reported: RunChangeRequest = serde_json::from_value(json!({
                    "event_id": Uuid::now_v7(), "run_id": run_id,
                    "claim_id": claim.claim_id, "change": change,
                }))
                .expect("a worker's report body");
                let authority = RunAuthority::RunProcess {
                    run_id,
                    claim_id: claim.claim_id,
                };
                change_run::<SqlRunHost>(store, authority, &reported)
                    .await
                    .unwrap_or_else(|error| {
                        panic!("{}: the report was refused: {error}", test_case.description)
                    });
            }
            let nodes = rows(
                store,
                "SELECT status FROM sqb_run_nodes WHERE run_id=$1 AND node_key='orders'",
                vec![Parameter::Id(run_id)],
            )
            .await;
            let error = read_person_run_node_errors::<Action, SqlRunHost>(
                store,
                (
                    (&roles.context, credentials(&roles.administrator)),
                    DefaultRole::None,
                ),
                ((roles.location_id, "development"), Action::ViewEvidence),
                &[RunNodeErrorKey {
                    run_id,
                    node_key: "orders".into(),
                }],
            )
            .await
            .expect("administrator")
            .remove(0)
            .error
            .expect("orders ran");
            assert_eq!(
                (nodes[0]["status"].as_str(), error.message.as_deref()),
                (Some("failed"), Some(test_case.expected_message)),
                "{}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
