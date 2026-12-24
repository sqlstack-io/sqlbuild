//! A member attempt a person's retry stopped that is still running after the retry ended: the retry speaks for the member, and the group run waits for the stopped attempt.

use crate::runs::models::SqlRunHost;
use std::collections::BTreeMap;

use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::main::execution::run_execution::run_execution;
use crate::runs::tests::claim_helpers::finish;
use crate::runs::tests::retry_helpers::{end_stopped_attempt, group_status, retry_while_stopping};
use crate::runs::tests::test_types::{OutlivedRetryGroupTestCase, OutlivedRetryOutcomesTestCase};
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_server::group_outcomes::models::UpstreamNodeOutcome;
use dagnet_server::groups::models::RunStatus;
use dagnet_server::lost_runs::models::StaleClaimTimeout;
use dagnet_server::runs::main::execution::advance_groups::advance_groups;
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use dagnet_server::runs::models::NodeOutcome;
use dagnet_server::runs::models::RunOutcome;

#[test]
fn given_a_stopped_member_attempt_that_ends_after_its_retry_when_the_dependent_is_claimed_then_it_reads_the_retry_s_outcomes()
 {
    let test_cases = [
        OutlivedRetryOutcomesTestCase {
            description: "SQLite, one retry",
            backend: Backend::Sqlite,
            retries: 1,
            expected_not_succeeded: &[],
        },
        OutlivedRetryOutcomesTestCase {
            description: "PostgreSQL, one retry",
            backend: Backend::Postgres,
            retries: 1,
            expected_not_succeeded: &[],
        },
        OutlivedRetryOutcomesTestCase {
            description: "SQLite, the retry retried while the first is still stopping",
            backend: Backend::Sqlite,
            retries: 2,
            expected_not_succeeded: &[],
        },
        OutlivedRetryOutcomesTestCase {
            description: "PostgreSQL, the retry retried while the first is still stopping",
            backend: Backend::Postgres,
            retries: 2,
            expected_not_succeeded: &[],
        },
    ];
    let mut completed = 0;
    for test_case in test_cases {
        run(async {
            let fixture = open_test_store(test_case.backend)
                .await
                .expect("required backend");
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let started = retry_while_stopping(store, test_case.retries).await;
            end_stopped_attempt(store, &started).await;
            let (limits, lease) = (BTreeMap::new(), &started.lease);
            let scope = (started.location_id, "development");
            advance_groups::<SqlRunHost>(store, lease, (&limits, scope))
                .await
                .expect("advance after the stopped attempt");
            let dependent = claim_next_run::<SqlRunHost>(store, lease, &limits, Some(scope))
                .await
                .expect("claim dependent")
                .expect("marts runs after the retry");
            let execution = run_execution(
                store,
                (dependent.request.run_id, dependent.claim_id),
                StaleClaimTimeout::default(),
            )
            .await
            .expect("execution")
            .expect("pinned");
            let not_succeeded: Vec<&str> = execution
                .upstream_outcomes
                .iter()
                .filter(|seed| seed.outcome != UpstreamNodeOutcome::Succeeded)
                .map(|seed| seed.node_key.as_str())
                .collect();
            assert_eq!(
                (dependent.request.job_key.as_deref(), not_succeeded),
                (Some("marts_job"), test_case.expected_not_succeeded.to_vec()),
                "{}: marts reads the retry, which built every upstream node, not the stopped attempt's cancelled ones",
                test_case.description
            );
            completed += 1;
            close_test_store(fixture).await;
        });
    }
    assert_eq!(completed, 4, "both backends and both retries run");
}

#[test]
fn given_a_stopped_member_attempt_still_running_when_every_member_has_ended_then_the_group_ends_only_after_it()
 {
    let test_cases = [
        OutlivedRetryGroupTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_statuses: (RunStatus::Running, RunStatus::Success),
        },
        OutlivedRetryGroupTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_statuses: (RunStatus::Running, RunStatus::Success),
        },
    ];
    let mut completed = 0;
    for test_case in test_cases {
        run(async {
            let fixture = open_test_store(test_case.backend)
                .await
                .expect("required backend");
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let started = retry_while_stopping(store, 1).await;
            let (limits, lease) = (BTreeMap::new(), &started.lease);
            let scope = (started.location_id, "development");
            let dependent = claim_next_run::<SqlRunHost>(store, lease, &limits, Some(scope))
                .await
                .expect("claim dependent")
                .expect("marts runs after the retry");
            finish(
                store,
                &dependent,
                (NodeOutcome::Success, RunOutcome::Success),
            )
            .await;
            for _ in 0..2 {
                advance_groups::<SqlRunHost>(store, lease, (&limits, scope))
                    .await
                    .expect("advance after every member");
            }
            let while_running: RunStatus = group_status(store, &started).await;
            end_stopped_attempt(store, &started).await;
            for _ in 0..2 {
                advance_groups::<SqlRunHost>(store, lease, (&limits, scope))
                    .await
                    .expect("advance after the stopped attempt");
            }
            assert_eq!(
                (while_running, group_status(store, &started).await),
                test_case.expected_statuses,
                "{}: the group waits for the stopped attempt, which doesn't fail it",
                test_case.description
            );
            completed += 1;
            close_test_store(fixture).await;
        });
    }
    assert_eq!(completed, 2, "both backends run");
}
