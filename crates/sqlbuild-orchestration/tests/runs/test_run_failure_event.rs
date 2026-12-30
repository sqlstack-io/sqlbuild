use crate::runs::models::SqlRunHost;
use std::cell::Cell;
use std::collections::BTreeMap;

use uuid::Uuid;

use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::platform::types::PlatformEvent;
use crate::runs::main::listings::list_runs::list_runs;
use crate::runs::models::{RunChange, RunFailurePhase};
use crate::runs::tests::failure_event_helpers::{MISSING, end_run, report, summarize};
use crate::runs::tests::failure_event_test_types::RunFailureSummary;
use crate::runs::tests::helpers::{queue, request, request_runs, snapshot};
use crate::runs::tests::test_types::{
    RunFailureEventTestCase, RunFailureListingTestCase, StoredFailurePhaseTestCase,
};
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use crate::store_recall::tests::helpers::read_recall_events;
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use dagnet_server::runs::models::NodeOutcome;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::TransactionMode;
use dagnet_store::store::testing::STATEMENTS;

#[test]
fn given_a_stored_failure_phase_when_read_then_both_spellings_of_a_run_process_that_never_started_read_the_same()
 {
    let test_cases = [
        StoredFailurePhaseTestCase {
            description: "a failure stored before the rename names the worker",
            stored_phase: "\"worker_start\"",
            expected_phase: RunFailurePhase::RunProcessStart,
        },
        StoredFailurePhaseTestCase {
            description: "a failure stored now names the run process",
            stored_phase: "\"run_process_start\"",
            expected_phase: RunFailurePhase::RunProcessStart,
        },
        StoredFailurePhaseTestCase {
            description: "another phase keeps its own name",
            stored_phase: "\"load\"",
            expected_phase: RunFailurePhase::Load,
        },
    ];
    for test_case in test_cases {
        let phase: RunFailurePhase =
            serde_json::from_str(test_case.stored_phase).expect(test_case.description);
        assert_eq!(phase, test_case.expected_phase, "{}", test_case.description);
    }
    assert_eq!(
        serde_json::to_string(&RunFailurePhase::RunProcessStart).expect("phase"),
        "\"run_process_start\"",
        "the server writes the run process's spelling, which the run page reads"
    );
}

#[test]
fn given_a_failed_run_when_it_finishes_then_its_run_failed_event_says_why_where_and_links_to_it() {
    let test_cases = [
        RunFailureEventTestCase {
            description: "SQLite: a model failing in its post-hook names the phase and links to the node and its output",
            backend: Backend::Sqlite,
            nodes: &[
                ("customers", NodeOutcome::Success, None),
                ("orders", NodeOutcome::Failed, Some("post_hook")),
            ],
            failed_end_audits: &[],
            expected_summary: RunFailureSummary {
                links_to_run: true,
                first_node: Some((
                    Some("post_hook".into()),
                    Some("?node=orders".into()),
                    Some("/output/orders".into()),
                )),
                first_audit: None,
                failed_audit_count: 0,
                succeeded_node_count: 1,
                error: None,
            },
        },
        RunFailureEventTestCase {
            description: "SQLite: a run failed only by an end-of-build audit names it, with the warehouse's error",
            backend: Backend::Sqlite,
            nodes: &[
                ("customers", NodeOutcome::Success, None),
                ("orders", NodeOutcome::Success, None),
            ],
            failed_end_audits: &["orders_match_payments"],
            expected_summary: RunFailureSummary {
                links_to_run: true,
                first_node: None,
                first_audit: Some((
                    "orders_match_payments".into(),
                    Some("42S02".into()),
                    Some(MISSING.into()),
                )),
                failed_audit_count: 1,
                succeeded_node_count: 2,
                error: None,
            },
        },
        RunFailureEventTestCase {
            description: "SQLite: a run that failed before any node says where, why and what to do, with secrets redacted",
            backend: Backend::Sqlite,
            nodes: &[],
            failed_end_audits: &[],
            expected_summary: RunFailureSummary {
                links_to_run: true,
                first_node: None,
                first_audit: None,
                failed_audit_count: 0,
                succeeded_node_count: 0,
                error: Some((
                    RunFailurePhase::Load,
                    Some("project could not be loaded".into()),
                    Some(
                        "Check the target's URL postgres://orders:[REDACTED]@warehouse.example.test/orders"
                            .into(),
                    ),
                )),
            },
        },
        RunFailureEventTestCase {
            description: "PostgreSQL: a model failing in its post-hook names the phase and links to the node and its output",
            backend: Backend::Postgres,
            nodes: &[
                ("customers", NodeOutcome::Success, None),
                ("orders", NodeOutcome::Failed, Some("post_hook")),
            ],
            failed_end_audits: &[],
            expected_summary: RunFailureSummary {
                links_to_run: true,
                first_node: Some((
                    Some("post_hook".into()),
                    Some("?node=orders".into()),
                    Some("/output/orders".into()),
                )),
                first_audit: None,
                failed_audit_count: 0,
                succeeded_node_count: 1,
                error: None,
            },
        },
        RunFailureEventTestCase {
            description: "PostgreSQL: a run failed only by an end-of-build audit names it, with the warehouse's error",
            backend: Backend::Postgres,
            nodes: &[
                ("customers", NodeOutcome::Success, None),
                ("orders", NodeOutcome::Success, None),
            ],
            failed_end_audits: &["orders_match_payments"],
            expected_summary: RunFailureSummary {
                links_to_run: true,
                first_node: None,
                first_audit: Some((
                    "orders_match_payments".into(),
                    Some("42S02".into()),
                    Some(MISSING.into()),
                )),
                failed_audit_count: 1,
                succeeded_node_count: 2,
                error: None,
            },
        },
        RunFailureEventTestCase {
            description: "PostgreSQL: a run that failed before any node says where, why and what to do, with secrets redacted",
            backend: Backend::Postgres,
            nodes: &[],
            failed_end_audits: &[],
            expected_summary: RunFailureSummary {
                links_to_run: true,
                first_node: None,
                first_audit: None,
                failed_audit_count: 0,
                succeeded_node_count: 0,
                error: Some((
                    RunFailurePhase::Load,
                    Some("project could not be loaded".into()),
                    Some(
                        "Check the target's URL postgres://orders:[REDACTED]@warehouse.example.test/orders"
                            .into(),
                    ),
                )),
            },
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
            let published = publish_snapshot(store, &snapshot(location))
                .await
                .expect("snapshot");
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            queue(
                store,
                &request(
                    (location, published.snapshot_id),
                    1,
                    1,
                    &["customers", "orders"],
                ),
            )
            .await;
            let claim = claim_next_run::<SqlRunHost>(store, &lease, &BTreeMap::new(), None)
                .await
                .expect("claim")
                .expect("available");
            report(store, &claim, RunChange::Started).await;
            end_run(
                store,
                &claim,
                (test_case.nodes, test_case.failed_end_audits),
            )
            .await;
            let events: Vec<PlatformEvent> = read_recall_events(store, 0, 200)
                .await
                .expect("facts")
                .into_iter()
                .filter(|row| row["event_type"] == "platform_run_failed")
                .map(|row| {
                    serde_json::from_value(row["payload"]["platform"].clone())
                        .expect("typed run failure")
                })
                .collect();
            let [PlatformEvent::RunFailed(failure)] = events.as_slice() else {
                panic!(
                    "{}: one run_failed event, got {events:?}",
                    test_case.description
                );
            };
            assert_eq!(
                summarize(failure),
                test_case.expected_summary,
                "{}",
                test_case.description
            );
            let runs = list_runs(store, (location, "development"), 10)
                .await
                .expect("list")
                .runs;
            assert_eq!(
                runs.iter()
                    .map(|run| run.failure.clone())
                    .collect::<Vec<_>>(),
                vec![failure.error.clone()],
                "{}: the run's read says why as its run_failed event does",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_page_of_runs_that_failed_outside_any_node_when_listed_then_each_says_why_in_a_bounded_number_of_statements()
 {
    let test_cases = [
        RunFailureListingTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_statement_budget: 20,
        },
        RunFailureListingTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_statement_budget: 20,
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
            let published = publish_snapshot(store, &snapshot(location))
                .await
                .expect("snapshot");
            let requests: Vec<_> = (1..=1000)
                .map(|id| request((location, published.snapshot_id), id, 1, &["orders"]))
                .collect();
            request_runs(store, &requests).await;
            let transaction = begin(store, TransactionMode::Write).await.expect("begin");
            let (transaction, _) = query(
                transaction,
                "UPDATE sqb_runs SET status='failed', status_reason='Couldn''t run: the project did not load; nothing ran'",
                vec![],
            )
            .await
            .expect("fail every run before it launched");
            commit(transaction).await.expect("commit");
            let (runs, issued) = STATEMENTS
                .scope(Cell::new(0), async {
                    let runs = list_runs(store, (location, "development"), 1000).await;
                    (runs, STATEMENTS.with(Cell::get))
                })
                .await;
            let runs = runs.expect("list").runs;
            assert_eq!(
                (
                    runs.len(),
                    runs.iter().filter(|run| run.failure.is_some()).count()
                ),
                (1000, 1000),
                "{}: every run says why it failed",
                test_case.description
            );
            assert!(
                issued <= test_case.expected_statement_budget,
                "{}: reading why a page of runs failed takes {issued} statements; one read per run would take thousands",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
