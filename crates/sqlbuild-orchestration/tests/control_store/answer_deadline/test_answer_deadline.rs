//! A control database that stops answering fails the server's statements and its health probe in time, instead of holding a writer until PostgreSQL's own limit or for ever.

use std::time::Duration;

use crate::control_store::tests::answer_deadline::test_types::{
    SilentProbeTestCase, SilentStatementTestCase, SlowSetupTestCase,
};
use crate::control_store::tests::answer_deadline_helpers::silenceable_store;
use crate::control_store::tests::store_helpers::{close_test_store, run};
use dagnet_server::health::models::Liveness;
use dagnet_server::health::models::ServerHealth;
use dagnet_store::causes::main::control_outage::control_outage;
use dagnet_store::causes::models::ControlCauseCase;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::TransactionMode;
use dagnet_store::store::testing::connection_lost;
use dagnet_store::store::testing::with_answer_deadline;

#[test]
fn given_a_control_database_that_stops_answering_mid_transaction_when_a_statement_runs_then_it_fails_in_time_as_a_lost_connection()
 {
    let test_cases = [
        SilentStatementTestCase {
            description: "a writer holding the writer lock",
            mode: TransactionMode::Write,
            expected_failure: Ok(Some((true, true))),
        },
        SilentStatementTestCase {
            description: "a read",
            mode: TransactionMode::Read,
            expected_failure: Ok(Some((true, true))),
        },
    ];
    for test_case in test_cases {
        run(with_answer_deadline(Duration::from_millis(500), async {
            let Some((fixture, store, proxy)) = silenceable_store().await else {
                return;
            };
            let transaction = begin(&store, test_case.mode).await.expect("begin");
            proxy.silence.send_replace(true);

            let failed = tokio::time::timeout(
                Duration::from_secs(10),
                query(transaction, "SELECT 1 AS one", Vec::new()),
            )
            .await
            .map(|result| {
                result
                    .err()
                    .map(|error| (connection_lost(&error), control_outage(&error)))
            })
            .map_err(|_| ());

            assert_eq!(
                failed, test_case.expected_failure,
                "{}",
                test_case.description
            );
            proxy.task.abort();
            close_test_store(fixture).await;
        }));
    }
}

#[test]
fn given_a_control_database_that_stops_answering_when_the_health_probe_reads_it_then_health_says_it_is_unreachable()
 {
    let test_cases = [SilentProbeTestCase {
        description: "both of the probe's reads go unanswered",
        expected_cause: Some(ControlCauseCase::Unreachable),
    }];
    for test_case in test_cases {
        run(with_answer_deadline(Duration::from_millis(500), async {
            let Some((fixture, store, proxy)) = silenceable_store().await else {
                return;
            };
            begin(&store, TransactionMode::Read)
                .await
                .expect("the pool's connection opens before the database goes silent");
            proxy.silence.send_replace(true);
            let health = ServerHealth::new("test", false);
            let (_stop, stopped) = tokio::sync::watch::channel(false);

            tokio::select! {
                () = dagnet_server::health::main::probe_control_database::probe_control_database(Liveness::from(store), health.clone(), stopped) => {},
                () = tokio::time::sleep(Duration::from_secs(4)) => {},
            }

            assert_eq!(
                health.control_cause().map(|cause| cause.case),
                test_case.expected_cause,
                "{}",
                test_case.description
            );
            proxy.task.abort();
            close_test_store(fixture).await;
        }));
    }
}

#[test]
fn given_a_test_wait_shorter_than_the_store_setup_when_a_silenceable_store_opens_then_its_migration_still_completes()
 {
    let test_cases = [SlowSetupTestCase {
        description: "a 1 ms wait, shorter than any migration statement",
        deadline: Duration::from_millis(1),
        expected_schema_versions: 1,
    }];
    for test_case in test_cases {
        run(with_answer_deadline(test_case.deadline, async {
            let Some((fixture, _store, proxy)) = silenceable_store().await else {
                return;
            };
            let versions = with_answer_deadline(Duration::from_secs(10), async {
                let transaction = begin(&fixture.store, TransactionMode::Read)
                    .await
                    .expect("begin");
                let (_transaction, rows) = query(
                    transaction,
                    "SELECT version FROM sqb_schema_version",
                    Vec::new(),
                )
                .await
                .expect("read the schema version");
                rows.len()
            })
            .await;

            assert_eq!(
                versions, test_case.expected_schema_versions,
                "{}",
                test_case.description
            );
            proxy.task.abort();
            close_test_store(fixture).await;
        }));
    }
}
