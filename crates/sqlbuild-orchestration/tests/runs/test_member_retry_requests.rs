//! A person's retry of a member job inside its group run, which is still going: the member's next attempt there, which its dependents wait for.

use std::collections::BTreeMap;

use uuid::Uuid;

use crate::runs::_helpers::lifecycle::reads::list_runs_in;
use crate::runs::main::execution::{
    advance_groups::advance_groups, claim_next_run::claim_next_run,
};
use crate::runs::main::listings::list_runs::list_runs;
use crate::runs::main::requests::request_member_retry::request_member_retry;
use crate::runs::main::requests::request_rerun::request_rerun;
use crate::runs::models::RunListing;
use crate::runs::models::{
    NodeOutcome, QueueWait, RetryMemberScope, RunChange, RunOutcome, RunReasonCode, RunStatus,
};
use crate::runs::models::{RerunRequest, RetryMemberRequest};
use crate::runs::tests::claim_helpers::{finish, wait_out_retry_delay};
use crate::runs::tests::helpers::{json_column, respell_stored_member_retry, rows};
use crate::runs::tests::retry_helpers::{
    claim_ready, fail_load, finish_as_executed, member_retry, messages_of, node_finished, refusal,
    report, rerun_only, retries_of, skipped_because, start_group_case, start_member_retry_group,
    view_only,
};
use crate::runs::tests::test_types::{
    MemberRetryAdmissionTestCase, MemberRetryRefusalTestCase, MemberRetryScopeTestCase,
    NodeLimitedMemberRetryTestCase, ReplacedMemberRetryTestCase, RerunGroupMemberRetryTestCase,
    ResumeDenialTestCase, ResumedMemberRetryTestCase, SkippedMemberResumeTestCase,
    UnstartedMemberRetryTestCase,
};
use crate::runs::types::RunsListing;
use crate::store::main::{begin::begin, commit::commit, migrate_store::migrate_store};
use crate::store::models::{Parameter, TransactionMode};
use crate::store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::store::tests::store_test_types::Backend;

#[test]
fn given_a_member_waiting_out_its_retry_delay_when_a_person_retries_it_then_their_attempt_replaces_the_retry_and_leaves_its_count()
 {
    let test_cases = [
        ReplacedMemberRetryTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_messages: &[
                "staging_job failed, retrying in 15 min (attempt 2 of 2)",
                "staging_job retry requested by orders-admin (attempt 2)",
                "staging_job failed, retrying in 15 min (attempt 3 of 3)",
                "staging_job succeeded on attempt 3",
            ],
        },
        ReplacedMemberRetryTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_messages: &[
                "staging_job failed, retrying in 15 min (attempt 2 of 2)",
                "staging_job retry requested by orders-admin (attempt 2)",
                "staging_job failed, retrying in 15 min (attempt 3 of 3)",
                "staging_job succeeded on attempt 3",
            ],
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
            let started = start_member_retry_group(store, (true, view_only())).await;
            let (limits, lease) = (BTreeMap::new(), &started.lease);
            let scope = (started.location_id, "development");
            let admin = (&started.context, started.people.0);
            finish(
                store,
                &started.staging,
                (NodeOutcome::Failed, RunOutcome::Failed),
            )
            .await;
            advance_groups(store, lease, (&limits, scope))
                .await
                .expect("advance after the failure");
            let automatic = Uuid::new_v5(&started.staging.request.run_id, b"retry");

            let request =
                member_retry(&started, ("staging_job", RetryMemberScope::UnfinishedNodes));
            let applied = request_member_retry(store, admin, &request)
                .await
                .expect("retry");
            let replayed = request_member_retry(store, admin, &request)
                .await
                .expect("replay");
            respell_stored_member_retry(store, request.run_id).await;
            let replayed_after_upgrade = request_member_retry(store, admin, &request)
                .await
                .expect("replay a retry stored before the job_group rename");
            assert_eq!(
                (applied, replayed, replayed_after_upgrade),
                (true, false, false),
                "{}: the same request queues one attempt, also against one stored with group_run_id",
                test_case.description
            );
            let transaction = begin(store, TransactionMode::Read).await.expect("begin");
            let (transaction, RunListing { runs: queued, .. }) =
                list_runs_in(transaction, scope, RunsListing::Queue(20))
                    .await
                    .expect("queue");
            commit(transaction).await.expect("commit");
            let staging: Vec<_> = queued
                .iter()
                .filter(|record| record.job_key.as_deref() == Some("staging_job"))
                .map(|record| {
                    (
                        record.run_id,
                        record.parent_run_id,
                        record.rerun_of_run_id,
                        record.member_attempt,
                    )
                })
                .collect();
            assert_eq!(
                staging,
                [(
                    request.run_id,
                    Some(started.group),
                    Some(automatic),
                    Some(2)
                )],
                "{}: the person's attempt is attempt 2 in place of the automatic retry",
                test_case.description
            );
            assert_eq!(
                retries_of(store, started.staging.request.run_id).await,
                [(
                    "cancelled".to_owned(),
                    vec![
                        "customers".to_owned(),
                        "inventory".to_owned(),
                        "products".to_owned()
                    ]
                )],
                "{}: the automatic retry is cancelled, not run beside it",
                test_case.description
            );
            let marts = queued
                .iter()
                .find(|record| record.job_key.as_deref() == Some("marts_job"))
                .expect("waiting dependent");
            assert_eq!(
                marts.queue.as_ref().expect("queue state").waits,
                vec![QueueWait::UpstreamJob {
                    run_id: request.run_id,
                    job_key: "staging_job".into(),
                    attempt: Some(2),
                }],
                "{}: the dependent waits for the person's attempt",
                test_case.description
            );

            let attempt = claim_next_run(store, lease, &limits, Some(scope))
                .await
                .expect("claim the person's attempt")
                .expect("due at once");
            assert_eq!(
                (attempt.request.run_id, attempt.request.retry),
                (request.run_id, None),
                "{}: the person's attempt starts without a retry delay",
                test_case.description
            );
            finish(store, &attempt, (NodeOutcome::Failed, RunOutcome::Failed)).await;
            advance_groups(store, lease, (&limits, scope))
                .await
                .expect("advance after the person's attempt");
            let next = Uuid::new_v5(&request.run_id, b"retry");
            wait_out_retry_delay(
                store,
                (lease, (&limits, scope)),
                (next, 900),
                test_case.description,
            )
            .await;
            let retry = claim_next_run(store, lease, &limits, Some(scope))
                .await
                .expect("claim the automatic retry")
                .expect("the policy's retry is still there");
            assert_eq!(retry.request.run_id, next);
            finish(store, &retry, (NodeOutcome::Success, RunOutcome::Success)).await;
            advance_groups(store, lease, (&limits, scope))
                .await
                .expect("advance after the retry");
            let dependent = claim_next_run(store, lease, &limits, Some(scope))
                .await
                .expect("claim dependent")
                .expect("dependent ready");
            assert_eq!(dependent.request.job_key.as_deref(), Some("marts_job"));
            finish(
                store,
                &dependent,
                (NodeOutcome::Success, RunOutcome::Success),
            )
            .await;
            for _ in 0..2 {
                advance_groups(store, lease, (&limits, scope))
                    .await
                    .expect("finish group");
            }
            let runs = list_runs(store, scope, 100).await.expect("runs").runs;
            assert_eq!(
                runs.iter()
                    .find(|record| record.run_id == started.group)
                    .expect("group")
                    .status,
                RunStatus::Success,
                "{}: the group succeeds on the member's final outcome",
                test_case.description
            );
            assert_eq!(
                messages_of(store, admin, (scope.0, started.group))
                    .await
                    .iter()
                    .filter(|message| message.starts_with("staging_job"))
                    .map(String::as_str)
                    .collect::<Vec<_>>(),
                test_case.expected_messages,
                "{}",
                test_case.description
            );
            completed += 1;
            close_test_store(fixture).await;
        });
    }
    assert_eq!(completed, 2, "both backends run");
}

#[test]
fn given_a_failed_member_when_a_person_retries_it_then_the_scope_decides_its_nodes() {
    let test_cases = [
        MemberRetryScopeTestCase {
            description: "SQLite unfinished nodes",
            backend: Backend::Sqlite,
            scope: RetryMemberScope::UnfinishedNodes,
            fixture: "member_retry_request.json",
            outcomes: (NodeOutcome::Failed, NodeOutcome::Success),
            expected_selection: &["customers", "inventory"],
        },
        MemberRetryScopeTestCase {
            description: "PostgreSQL unfinished nodes",
            backend: Backend::Postgres,
            scope: RetryMemberScope::UnfinishedNodes,
            fixture: "member_retry_request.json",
            outcomes: (NodeOutcome::Failed, NodeOutcome::Success),
            expected_selection: &["customers", "inventory"],
        },
        MemberRetryScopeTestCase {
            description: "SQLite whole job",
            backend: Backend::Sqlite,
            scope: RetryMemberScope::WholeJob,
            fixture: "member_retry_request.json",
            outcomes: (NodeOutcome::Failed, NodeOutcome::Success),
            expected_selection: &["customers", "inventory", "products"],
        },
        MemberRetryScopeTestCase {
            description: "PostgreSQL whole job",
            backend: Backend::Postgres,
            scope: RetryMemberScope::WholeJob,
            fixture: "member_retry_request.json",
            outcomes: (NodeOutcome::Failed, NodeOutcome::Success),
            expected_selection: &["customers", "inventory", "products"],
        },
        MemberRetryScopeTestCase {
            description: "SQLite unfinished nodes after a self-skip",
            backend: Backend::Sqlite,
            scope: RetryMemberScope::UnfinishedNodes,
            fixture: "member_retry_request.json",
            outcomes: (NodeOutcome::Skipped, NodeOutcome::Failed),
            expected_selection: &["products"],
        },
        MemberRetryScopeTestCase {
            description: "PostgreSQL unfinished nodes after a self-skip",
            backend: Backend::Postgres,
            scope: RetryMemberScope::UnfinishedNodes,
            fixture: "member_retry_request.json",
            outcomes: (NodeOutcome::Skipped, NodeOutcome::Failed),
            expected_selection: &["products"],
        },
        MemberRetryScopeTestCase {
            description: "SQLite whole job after a self-skip",
            backend: Backend::Sqlite,
            scope: RetryMemberScope::WholeJob,
            fixture: "member_retry_request.json",
            outcomes: (NodeOutcome::Skipped, NodeOutcome::Failed),
            expected_selection: &["customers", "inventory", "products"],
        },
        MemberRetryScopeTestCase {
            description: "PostgreSQL whole job after a self-skip",
            backend: Backend::Postgres,
            scope: RetryMemberScope::WholeJob,
            fixture: "member_retry_request.json",
            outcomes: (NodeOutcome::Skipped, NodeOutcome::Failed),
            expected_selection: &["customers", "inventory", "products"],
        },
        MemberRetryScopeTestCase {
            description: "SQLite unfinished nodes after a fail-fast stop",
            backend: Backend::Sqlite,
            scope: RetryMemberScope::UnfinishedNodes,
            fixture: "member_retry_fail_fast.json",
            outcomes: (NodeOutcome::NotRun, NodeOutcome::Failed),
            expected_selection: &["customers", "inventory", "products"],
        },
        MemberRetryScopeTestCase {
            description: "SQLite unfinished nodes after a self-skip in a fail-fast build",
            backend: Backend::Sqlite,
            scope: RetryMemberScope::UnfinishedNodes,
            fixture: "member_retry_fail_fast.json",
            outcomes: (NodeOutcome::Skipped, NodeOutcome::Failed),
            expected_selection: &["products"],
        },
        MemberRetryScopeTestCase {
            description: "PostgreSQL unfinished nodes after a fail-fast stop",
            backend: Backend::Postgres,
            scope: RetryMemberScope::UnfinishedNodes,
            fixture: "member_retry_fail_fast.json",
            outcomes: (NodeOutcome::NotRun, NodeOutcome::Failed),
            expected_selection: &["customers", "inventory", "products"],
        },
        MemberRetryScopeTestCase {
            description: "PostgreSQL unfinished nodes after a self-skip in a fail-fast build",
            backend: Backend::Postgres,
            scope: RetryMemberScope::UnfinishedNodes,
            fixture: "member_retry_fail_fast.json",
            outcomes: (NodeOutcome::Skipped, NodeOutcome::Failed),
            expected_selection: &["products"],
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
            let started = start_group_case(store, (test_case.fixture, false, view_only())).await;
            let (limits, lease) = (BTreeMap::new(), &started.lease);
            let scope = (started.location_id, "development");
            let admin = (&started.context, started.people.0);
            let (customers, products) = test_case.outcomes;
            for change in [
                RunChange::Started,
                node_finished("customers", customers),
                skipped_because("inventory", "customers"),
                node_finished("products", products),
                RunChange::Finished {
                    outcome: RunOutcome::Failed,
                    reason: "a node failed".into(),
                    reason_code: None,
                    exit_code: Some(1),
                    help: None,
                },
            ] {
                report(store, &started.staging, change).await;
            }
            advance_groups(store, lease, (&limits, scope))
                .await
                .expect("advance after the failure");

            let request = member_retry(&started, ("staging_job", test_case.scope));
            assert!(
                request_member_retry(store, admin, &request)
                    .await
                    .expect("retry"),
                "{}: queued",
                test_case.description
            );
            let attempt = claim_next_run(store, lease, &limits, Some(scope))
                .await
                .expect("claim")
                .expect("the person's attempt is ready while marts waits for it");
            assert_eq!(
                (
                    attempt.request.run_id,
                    attempt.request.member_attempt,
                    attempt
                        .request
                        .selection
                        .iter()
                        .map(String::as_str)
                        .collect::<Vec<_>>()
                ),
                (
                    request.run_id,
                    Some(2),
                    test_case.expected_selection.to_vec()
                ),
                "{}",
                test_case.description
            );
            completed += 1;
            close_test_store(fixture).await;
        });
    }
    assert_eq!(completed, 12, "both backends run");
}

#[test]
fn given_a_group_run_when_a_person_retries_a_member_it_cannot_then_each_request_is_refused_without_a_new_attempt()
 {
    let expected_refusals = [
        "invalid control-plane data: marts_job hasn't started yet",
        "invalid control-plane data: inventory_job is not a member of this job group run",
        "control-plane operation denied: missing run.rerun permission for this target; granted by roles: operator, developer, admin",
        "invalid control-plane data: staging_job has no unfinished nodes; retry the whole job instead",
        "invalid control-plane data: group run has ended; start a new run instead",
    ];
    let test_cases = [
        MemberRetryRefusalTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_refusals,
        },
        MemberRetryRefusalTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_refusals,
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
            let started = start_member_retry_group(store, (false, view_only())).await;
            let (limits, lease) = (BTreeMap::new(), &started.lease);
            let scope = (started.location_id, "development");
            let admin = (&started.context, started.people.0);
            let support = (&started.context, started.people.1);
            let unfinished = RetryMemberScope::UnfinishedNodes;
            let mut refusals = Vec::new();
            for (job, credentials) in [
                ("marts_job", admin),
                ("inventory_job", admin),
                ("staging_job", support),
            ] {
                let request = member_retry(&started, (job, unfinished));
                refusals.push(refusal(
                    request_member_retry(store, credentials, &request).await,
                ));
            }
            finish(
                store,
                &started.staging,
                (NodeOutcome::Success, RunOutcome::Success),
            )
            .await;
            advance_groups(store, lease, (&limits, scope))
                .await
                .expect("advance after staging");
            let request = member_retry(&started, ("staging_job", unfinished));
            refusals.push(refusal(request_member_retry(store, admin, &request).await));
            let dependent = claim_next_run(store, lease, &limits, Some(scope))
                .await
                .expect("claim dependent")
                .expect("dependent ready");
            finish(
                store,
                &dependent,
                (NodeOutcome::Success, RunOutcome::Success),
            )
            .await;
            for _ in 0..2 {
                advance_groups(store, lease, (&limits, scope))
                    .await
                    .expect("finish group");
            }
            let request = member_retry(&started, ("staging_job", RetryMemberScope::WholeJob));
            refusals.push(refusal(request_member_retry(store, admin, &request).await));

            assert_eq!(
                refusals, test_case.expected_refusals,
                "{}",
                test_case.description
            );
            assert_eq!(
                rows(
                    store,
                    "SELECT run_id FROM sqb_runs WHERE parent_run_id=$1 AND job_key='staging_job'",
                    vec![Parameter::Id(started.group)],
                )
                .await
                .len(),
                1,
                "{}: no refused request queued an attempt",
                test_case.description
            );
            completed += 1;
            close_test_store(fixture).await;
        });
    }
    assert_eq!(completed, 2, "both backends run");
}

#[test]
fn given_a_running_member_when_a_person_retries_it_then_it_is_stopped_and_the_group_waits_for_the_next_attempt()
 {
    let test_cases = [
        MemberRetryScopeTestCase {
            description: "SQLite, unfinished nodes",
            backend: Backend::Sqlite,
            scope: RetryMemberScope::UnfinishedNodes,
            fixture: "member_retry_request.json",
            outcomes: (NodeOutcome::Failed, NodeOutcome::Success),
            expected_selection: &["inventory", "products"],
        },
        MemberRetryScopeTestCase {
            description: "PostgreSQL, unfinished nodes",
            backend: Backend::Postgres,
            scope: RetryMemberScope::UnfinishedNodes,
            fixture: "member_retry_request.json",
            outcomes: (NodeOutcome::Failed, NodeOutcome::Success),
            expected_selection: &["inventory", "products"],
        },
        MemberRetryScopeTestCase {
            description: "SQLite, whole job",
            backend: Backend::Sqlite,
            scope: RetryMemberScope::WholeJob,
            fixture: "member_retry_request.json",
            outcomes: (NodeOutcome::Failed, NodeOutcome::Success),
            expected_selection: &["customers", "inventory", "products"],
        },
        MemberRetryScopeTestCase {
            description: "PostgreSQL, whole job",
            backend: Backend::Postgres,
            scope: RetryMemberScope::WholeJob,
            fixture: "member_retry_request.json",
            outcomes: (NodeOutcome::Failed, NodeOutcome::Success),
            expected_selection: &["customers", "inventory", "products"],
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
            let started = start_member_retry_group(
                store,
                (false, rerun_only(&["customers", "inventory", "products"])),
            )
            .await;
            let (limits, lease) = (BTreeMap::new(), &started.lease);
            let scope = (started.location_id, "development");
            let admin = (&started.context, started.people.0);
            let running = &started.staging;
            report(store, running, RunChange::Started).await;
            report(
                store,
                running,
                node_finished("customers", NodeOutcome::Success),
            )
            .await;

            let support = (&started.context, started.people.1);
            let denied = member_retry(&started, ("staging_job", test_case.scope));
            assert_eq!(
                refusal(request_member_retry(store, support, &denied).await),
                "control-plane operation denied: missing run.cancel permission for this target; granted by roles: operator, developer, admin",
                "{}: stopping the running attempt needs run.cancel as well",
                test_case.description
            );
            let request = member_retry(&started, ("staging_job", test_case.scope));
            assert!(
                request_member_retry(store, admin, &request)
                    .await
                    .expect("retry the running member"),
                "{}: the retry is queued while staging_job runs",
                test_case.description
            );
            let stopping = rows(
                store,
                "SELECT status, cancel_requested_at FROM sqb_runs WHERE run_id=$1",
                vec![Parameter::Id(running.request.run_id)],
            )
            .await;
            assert_eq!(
                (
                    stopping[0]["status"].as_str(),
                    stopping[0]["cancel_requested_at"].is_null()
                ),
                (Some("running"), false),
                "{}: the running attempt is asked to stop",
                test_case.description
            );
            report(
                store,
                running,
                RunChange::Finished {
                    outcome: RunOutcome::Cancelled,
                    reason: "cancelled".into(),
                    reason_code: Some(RunReasonCode::Cancelled),
                    exit_code: None,
                    help: None,
                },
            )
            .await;
            advance_groups(store, lease, (&limits, scope))
                .await
                .expect("advance after the stopped attempt");
            let attempt = claim_next_run(store, lease, &limits, Some(scope))
                .await
                .expect("claim the person's attempt")
                .expect("ready once the stopped attempt ends");
            assert_eq!(
                (
                    attempt.request.run_id,
                    attempt.request.rerun_of_run_id,
                    attempt.request.member_attempt,
                    attempt
                        .request
                        .selection
                        .iter()
                        .map(String::as_str)
                        .collect::<Vec<_>>(),
                ),
                (
                    request.run_id,
                    Some(running.request.run_id),
                    Some(2),
                    test_case.expected_selection.to_vec()
                ),
                "{}: attempt 2 builds what the scope selects",
                test_case.description
            );
            finish(store, &attempt, (NodeOutcome::Success, RunOutcome::Success)).await;
            advance_groups(store, lease, (&limits, scope))
                .await
                .expect("advance after attempt 2");
            let dependent = claim_next_run(store, lease, &limits, Some(scope))
                .await
                .expect("claim dependent")
                .expect("marts runs after attempt 2");
            assert_eq!(dependent.request.job_key.as_deref(), Some("marts_job"));
            finish(
                store,
                &dependent,
                (NodeOutcome::Success, RunOutcome::Success),
            )
            .await;
            for _ in 0..2 {
                advance_groups(store, lease, (&limits, scope))
                    .await
                    .expect("finish group");
            }
            let group = list_runs(store, scope, 100)
                .await
                .expect("runs")
                .runs
                .into_iter()
                .find(|record| record.run_id == started.group)
                .expect("group listed")
                .status;
            assert_eq!(
                group,
                RunStatus::Success,
                "{}: the stopped attempt doesn't fail the group",
                test_case.description
            );
            completed += 1;
            close_test_store(fixture).await;
        });
    }
    assert_eq!(completed, 4, "both backends and scopes run");
}

#[test]
fn given_an_automatic_member_retry_that_ends_before_it_starts_when_it_fails_then_it_still_spends_the_policy()
 {
    let test_cases = [
        UnstartedMemberRetryTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_later_retries: 0,
        },
        UnstartedMemberRetryTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_later_retries: 0,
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
            let started = start_member_retry_group(store, (true, view_only())).await;
            let (limits, lease) = (BTreeMap::new(), &started.lease);
            let scope = (started.location_id, "development");
            finish(
                store,
                &started.staging,
                (NodeOutcome::Failed, RunOutcome::Failed),
            )
            .await;
            advance_groups(store, lease, (&limits, scope))
                .await
                .expect("advance after the failure");
            let automatic = Uuid::new_v5(&started.staging.request.run_id, b"retry");
            wait_out_retry_delay(
                store,
                (lease, (&limits, scope)),
                (automatic, 900),
                test_case.description,
            )
            .await;
            let retry = claim_next_run(store, lease, &limits, Some(scope))
                .await
                .expect("claim the retry")
                .expect("retry ready");
            report(
                store,
                &retry,
                RunChange::Finished {
                    outcome: RunOutcome::Failed,
                    reason: "the worker refused the run".into(),
                    reason_code: None,
                    exit_code: Some(1),
                    help: None,
                },
            )
            .await;
            advance_groups(store, lease, (&limits, scope))
                .await
                .expect("advance after the refused retry");
            assert_eq!(
                retries_of(store, automatic).await.len(),
                test_case.expected_later_retries,
                "{}: a retry that never started still counts against the policy",
                test_case.description
            );
            completed += 1;
            close_test_store(fixture).await;
        });
    }
    assert_eq!(completed, 2, "both backends run");
}

#[test]
fn given_a_person_who_may_rerun_only_a_narrowed_retry_when_they_retry_the_whole_job_then_it_is_denied()
 {
    let expected_refusals = [
        "control-plane operation denied: missing run.rerun permission for this target; granted by roles: operator, developer, admin",
        "",
    ];
    let test_cases = [
        NodeLimitedMemberRetryTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_refusals,
        },
        NodeLimitedMemberRetryTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_refusals,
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
            let started =
                start_member_retry_group(store, (true, rerun_only(&["customers", "inventory"])))
                    .await;
            let (limits, lease) = (BTreeMap::new(), &started.lease);
            let scope = (started.location_id, "development");
            let support = (&started.context, started.people.1);
            for change in [
                RunChange::Started,
                node_finished("customers", NodeOutcome::Failed),
                node_finished("inventory", NodeOutcome::Failed),
                node_finished("products", NodeOutcome::Success),
                RunChange::Finished {
                    outcome: RunOutcome::Failed,
                    reason: "customers and inventory failed".into(),
                    reason_code: None,
                    exit_code: Some(1),
                    help: None,
                },
            ] {
                report(store, &started.staging, change).await;
            }
            advance_groups(store, lease, (&limits, scope))
                .await
                .expect("advance after the failure");
            let automatic = Uuid::new_v5(&started.staging.request.run_id, b"retry");
            wait_out_retry_delay(
                store,
                (lease, (&limits, scope)),
                (automatic, 900),
                test_case.description,
            )
            .await;
            let retry = claim_next_run(store, lease, &limits, Some(scope))
                .await
                .expect("claim the retry")
                .expect("retry ready");
            finish(store, &retry, (NodeOutcome::Failed, RunOutcome::Failed)).await;
            advance_groups(store, lease, (&limits, scope))
                .await
                .expect("advance after the retry");

            let mut refusals = Vec::new();
            for scope in [
                RetryMemberScope::WholeJob,
                RetryMemberScope::UnfinishedNodes,
            ] {
                let request = member_retry(&started, ("staging_job", scope));
                refusals.push(refusal(
                    request_member_retry(store, support, &request).await,
                ));
            }
            assert_eq!(
                refusals, test_case.expected_refusals,
                "{}: the whole job writes products, which the person may not rerun",
                test_case.description
            );
            completed += 1;
            close_test_store(fixture).await;
        });
    }
    assert_eq!(completed, 2, "both backends run");
}

#[test]
fn given_a_group_run_that_reruns_an_earlier_one_when_a_person_retries_a_member_whole_then_it_runs_the_member_s_whole_selection()
 {
    let test_cases = [
        RerunGroupMemberRetryTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_selection: &["customers", "inventory", "products"],
        },
        RerunGroupMemberRetryTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_selection: &["customers", "inventory", "products"],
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
            let started = start_member_retry_group(store, (false, view_only())).await;
            let (limits, lease) = (BTreeMap::new(), &started.lease);
            let scope = (started.location_id, "development");
            let admin = (&started.context, started.people.0);
            finish(
                store,
                &started.staging,
                (NodeOutcome::Failed, RunOutcome::Failed),
            )
            .await;
            advance_groups(store, lease, (&limits, scope))
                .await
                .expect("advance after the failure");
            let dependent = claim_next_run(store, lease, &limits, Some(scope))
                .await
                .expect("claim dependent")
                .expect("dependent ready");
            finish(
                store,
                &dependent,
                (NodeOutcome::Success, RunOutcome::Success),
            )
            .await;
            for _ in 0..2 {
                advance_groups(store, lease, (&limits, scope))
                    .await
                    .expect("finish the first group run");
            }
            let rerun = Uuid::now_v7();
            request_rerun(
                store,
                (&started.context, None),
                &RerunRequest {
                    run_id: rerun,
                    source_run_id: started.group,
                    from_failure: false,
                    reason: "Run the nightly group again".into(),
                    priority: 0,
                    nodes: Vec::new(),
                },
            )
            .await
            .expect("rerun the group");
            advance_groups(store, lease, (&limits, scope))
                .await
                .expect("start the rerun");
            let staging = claim_next_run(store, lease, &limits, Some(scope))
                .await
                .expect("claim staging")
                .expect("staging ready");
            finish(store, &staging, (NodeOutcome::Failed, RunOutcome::Failed)).await;
            advance_groups(store, lease, (&limits, scope))
                .await
                .expect("advance after the rerun's failure");

            let request = RetryMemberRequest {
                run_id: Uuid::now_v7(),
                job_group_run_id: rerun,
                job_key: "staging_job".into(),
                scope: RetryMemberScope::WholeJob,
                reason: "Retried from the web UI".into(),
            };
            assert!(
                request_member_retry(store, admin, &request)
                    .await
                    .expect("retry"),
                "{}: queued",
                test_case.description
            );
            let attempt = claim_next_run(store, lease, &limits, Some(scope))
                .await
                .expect("claim")
                .expect("the person's attempt is ready");
            assert_eq!(
                (
                    attempt.request.run_id,
                    attempt
                        .request
                        .selection
                        .iter()
                        .map(String::as_str)
                        .collect::<Vec<_>>()
                ),
                (request.run_id, test_case.expected_selection.to_vec()),
                "{}",
                test_case.description
            );
            completed += 1;
            close_test_store(fixture).await;
        });
    }
    assert_eq!(completed, 2, "both backends run");
}

#[test]
fn given_a_person_s_retry_still_running_when_an_unrelated_member_s_upstream_ends_then_that_member_starts_before_the_retry_ends()
 {
    let test_cases = [
        MemberRetryAdmissionTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_while_retrying: &["inventory_job"],
            expected_retry_status: "running",
            expected_group: RunStatus::Success,
        },
        MemberRetryAdmissionTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_while_retrying: &["inventory_job"],
            expected_retry_status: "running",
            expected_group: RunStatus::Success,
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
            let started = start_group_case(
                store,
                ("member_retry_admits_others.json", false, view_only()),
            )
            .await;
            let (limits, lease) = (BTreeMap::new(), &started.lease);
            let scope = (started.location_id, "development");
            let mut first = claim_ready(store, &started).await;
            first.insert(
                started.staging.request.job_key.clone().unwrap_or_default(),
                started.staging.clone(),
            );
            finish(
                store,
                &first["loads_job"],
                (NodeOutcome::Failed, RunOutcome::Failed),
            )
            .await;
            advance_groups(store, lease, (&limits, scope))
                .await
                .expect("advance after the load fails");
            let request = member_retry(&started, ("loads_job", RetryMemberScope::UnfinishedNodes));
            assert!(
                request_member_retry(store, (&started.context, started.people.0), &request)
                    .await
                    .expect("retry"),
                "{}: queued",
                test_case.description
            );
            let retried = claim_ready(store, &started).await;
            assert_eq!(
                retried.keys().map(String::as_str).collect::<Vec<_>>(),
                ["loads_job"],
                "{}: only the retry is ready while products builds",
                test_case.description
            );
            report(store, &retried["loads_job"], RunChange::Started).await;

            finish(
                store,
                &first["products_job"],
                (NodeOutcome::Success, RunOutcome::Success),
            )
            .await;
            advance_groups(store, lease, (&limits, scope))
                .await
                .expect("advance after products ends");
            let admitted = claim_ready(store, &started).await;
            let retry_status = rows(
                store,
                "SELECT status FROM sqb_runs WHERE run_id=$1",
                vec![Parameter::Id(retried["loads_job"].request.run_id)],
            )
            .await
            .first()
            .and_then(|row| row["status"].as_str().map(str::to_owned))
            .unwrap_or_default();
            assert_eq!(
                (
                    admitted.keys().map(String::as_str).collect::<Vec<_>>(),
                    retry_status.as_str()
                ),
                (
                    test_case.expected_while_retrying.to_vec(),
                    test_case.expected_retry_status
                ),
                "{}: inventory_job starts once products ends, while the load's retry still runs",
                test_case.description
            );

            for change in [
                node_finished("customers", NodeOutcome::Success),
                RunChange::Finished {
                    outcome: RunOutcome::Success,
                    reason: "customers built".into(),
                    reason_code: None,
                    exit_code: Some(0),
                    help: None,
                },
            ] {
                report(store, &retried["loads_job"], change).await;
            }
            finish(
                store,
                &admitted["inventory_job"],
                (NodeOutcome::Success, RunOutcome::Success),
            )
            .await;
            for _ in 0..2 {
                advance_groups(store, lease, (&limits, scope))
                    .await
                    .expect("finish group");
            }
            let runs = list_runs(store, scope, 100).await.expect("runs").runs;
            assert_eq!(
                runs.iter()
                    .find(|record| record.run_id == started.group)
                    .map(|group| group.status),
                Some(test_case.expected_group),
                "{}: the group ends on the retry's outcome",
                test_case.description
            );
            completed += 1;
            close_test_store(fixture).await;
        });
    }
    assert_eq!(completed, 2, "both backends run");
}

#[test]
fn given_a_member_that_skipped_nodes_because_another_failed_when_a_person_retries_that_one_then_its_nodes_resume_after_it()
 {
    const SKIPPED: &[(&str, &str)] = &[("inventory", "customers"), ("orders", "customers")];
    let test_cases = [
        ResumedMemberRetryTestCase {
            description: "SQLite, the retry succeeds",
            backend: Backend::Sqlite,
            upstream: (NodeOutcome::Success, RunOutcome::Success),
            expected_skipped: &[],
            expected_group: (RunStatus::Success, None),
        },
        ResumedMemberRetryTestCase {
            description: "PostgreSQL, the retry succeeds",
            backend: Backend::Postgres,
            upstream: (NodeOutcome::Success, RunOutcome::Success),
            expected_skipped: &[],
            expected_group: (RunStatus::Success, None),
        },
        ResumedMemberRetryTestCase {
            description: "SQLite, the retry fails again",
            backend: Backend::Sqlite,
            upstream: (NodeOutcome::Failed, RunOutcome::Failed),
            expected_skipped: SKIPPED,
            expected_group: (RunStatus::Failed, Some(RunReasonCode::MemberFailed)),
        },
        ResumedMemberRetryTestCase {
            description: "PostgreSQL, the retry fails again",
            backend: Backend::Postgres,
            upstream: (NodeOutcome::Failed, RunOutcome::Failed),
            expected_skipped: SKIPPED,
            expected_group: (RunStatus::Failed, Some(RunReasonCode::MemberFailed)),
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
            let started = start_group_case(
                store,
                ("member_retry_resumes_blocked.json", false, view_only()),
            )
            .await;
            let (limits, lease) = (BTreeMap::new(), &started.lease);
            let scope = (started.location_id, "development");
            let admin = (&started.context, started.people.0);
            let mut first = claim_ready(store, &started).await;
            first.insert(
                started.staging.request.job_key.clone().unwrap_or_default(),
                started.staging.clone(),
            );
            finish(
                store,
                &first["loads_job"],
                (NodeOutcome::Failed, RunOutcome::Failed),
            )
            .await;
            advance_groups(store, lease, (&limits, scope))
                .await
                .expect("advance after the load fails");
            let blocked = claim_ready(store, &started).await;
            assert_eq!(
                finish_as_executed(store, (&blocked["orders_job"], RunOutcome::Failed)).await,
                SKIPPED
                    .iter()
                    .map(|(node, cause)| ((*node).to_owned(), (*cause).to_owned()))
                    .collect(),
                "{}: orders_job ends skipping what reads customers",
                test_case.description
            );
            advance_groups(store, lease, (&limits, scope))
                .await
                .expect("advance after orders_job ends");

            let request = member_retry(&started, ("loads_job", RetryMemberScope::UnfinishedNodes));
            assert!(
                request_member_retry(store, admin, &request)
                    .await
                    .expect("retry"),
                "{}: queued",
                test_case.description
            );
            let transaction = begin(store, TransactionMode::Read).await.expect("begin");
            let (transaction, RunListing { runs: queued, .. }) =
                list_runs_in(transaction, scope, RunsListing::Queue(20))
                    .await
                    .expect("queue");
            commit(transaction).await.expect("commit");
            let resumed = queued
                .iter()
                .find(|record| record.job_key.as_deref() == Some("orders_job"))
                .expect("orders_job's next attempt is queued");
            assert_eq!(
                (
                    resumed.run_id,
                    resumed.member_attempt,
                    resumed.queue.as_ref().expect("queue state").waits.clone()
                ),
                (
                    Uuid::new_v5(&request.run_id, b"resume/orders_job"),
                    Some(2),
                    vec![QueueWait::UpstreamJob {
                        run_id: request.run_id,
                        job_key: "loads_job".into(),
                        attempt: Some(2),
                    }]
                ),
                "{}: orders_job's attempt 2 waits for the load's",
                test_case.description
            );
            let retried = claim_ready(store, &started).await;
            assert_eq!(
                retried.keys().map(String::as_str).collect::<Vec<_>>(),
                ["loads_job"],
                "{}: only the load is ready",
                test_case.description
            );
            finish(store, &retried["loads_job"], test_case.upstream).await;
            advance_groups(store, lease, (&limits, scope))
                .await
                .expect("advance after the load's retry");
            let resumed = claim_ready(store, &started).await;
            let resumed = &resumed["orders_job"];
            assert_eq!(
                (
                    resumed.request.run_id,
                    resumed
                        .request
                        .selection
                        .iter()
                        .map(String::as_str)
                        .collect::<Vec<_>>()
                ),
                (
                    Uuid::new_v5(&request.run_id, b"resume/orders_job"),
                    vec!["inventory", "orders"]
                ),
                "{}: orders_job's attempt 2 builds the nodes it skipped",
                test_case.description
            );
            assert_eq!(
                finish_as_executed(store, (resumed, test_case.upstream.1)).await,
                test_case
                    .expected_skipped
                    .iter()
                    .map(|(node, cause)| ((*node).to_owned(), (*cause).to_owned()))
                    .collect(),
                "{}: what attempt 2 skips, and why",
                test_case.description
            );
            finish(
                store,
                &first["products_job"],
                (NodeOutcome::Success, RunOutcome::Success),
            )
            .await;
            for _ in 0..2 {
                advance_groups(store, lease, (&limits, scope))
                    .await
                    .expect("finish group");
            }
            let runs = list_runs(store, scope, 100).await.expect("runs").runs;
            let group = runs
                .iter()
                .find(|record| record.run_id == started.group)
                .expect("group");
            assert_eq!(
                (group.status, group.reason_code),
                test_case.expected_group,
                "{}: the group ends on the latest attempts, saying why when it failed",
                test_case.description
            );
            assert!(
                messages_of(store, admin, (scope.0, started.group))
                    .await
                    .iter()
                    .any(|message| message
                        == "orders_job resumes after loads_job's retry, requested by orders-admin (attempt 2)"),
                "{}: the group run says why orders_job runs again",
                test_case.description
            );
            completed += 1;
            close_test_store(fixture).await;
        });
    }
    assert_eq!(completed, 4, "both backends run");
}

#[test]
fn given_a_blocked_member_with_a_failure_of_its_own_when_a_person_retries_the_upstream_then_it_is_left_for_its_own_retry()
 {
    let test_cases = [
        MemberRetryScopeTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            scope: RetryMemberScope::UnfinishedNodes,
            fixture: "member_retry_request.json",
            outcomes: (NodeOutcome::Failed, NodeOutcome::Success),
            expected_selection: &["orders"],
        },
        MemberRetryScopeTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            scope: RetryMemberScope::UnfinishedNodes,
            fixture: "member_retry_request.json",
            outcomes: (NodeOutcome::Failed, NodeOutcome::Success),
            expected_selection: &["orders"],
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
            let started = start_group_case(
                store,
                ("member_retry_resumes_blocked.json", false, view_only()),
            )
            .await;
            let (limits, lease) = (BTreeMap::new(), &started.lease);
            let scope = (started.location_id, "development");
            let admin = (&started.context, started.people.0);
            let mut first = claim_ready(store, &started).await;
            first.insert(
                started.staging.request.job_key.clone().unwrap_or_default(),
                started.staging.clone(),
            );
            finish(
                store,
                &first["loads_job"],
                (NodeOutcome::Failed, RunOutcome::Failed),
            )
            .await;
            advance_groups(store, lease, (&limits, scope))
                .await
                .expect("advance after the load fails");
            let blocked = claim_ready(store, &started).await;
            for change in [
                RunChange::Started,
                RunChange::NodeFinished {
                    node_key: "inventory".into(),
                    outcome: NodeOutcome::Skipped,
                    rows_affected: None,
                    table_rows: None,
                    no_change_reason: None,
                    error_code: None,
                    skipped_because_of: Some("customers".into()),
                    error_message: None,
                    phase: None,
                    action: None,
                    warnings: Vec::new(),
                    soft_skip: false,
                },
                node_finished("orders", NodeOutcome::Failed),
                RunChange::Finished {
                    outcome: RunOutcome::Failed,
                    reason: "orders failed".into(),
                    reason_code: None,
                    exit_code: Some(1),
                    help: None,
                },
            ] {
                report(store, &blocked["orders_job"], change).await;
            }
            advance_groups(store, lease, (&limits, scope))
                .await
                .expect("advance after orders_job ends");

            let upstream = member_retry(&started, ("loads_job", RetryMemberScope::UnfinishedNodes));
            assert!(
                request_member_retry(store, admin, &upstream)
                    .await
                    .expect("retry the load"),
                "{}: the load's retry is queued",
                test_case.description
            );
            let own = member_retry(&started, ("orders_job", test_case.scope));
            assert!(
                request_member_retry(store, admin, &own)
                    .await
                    .expect("orders_job has no attempt queued, so a person may retry it"),
                "{}: orders_job's retry is queued",
                test_case.description
            );
            let selection: Vec<String> = serde_json::from_value(json_column(
                &rows(
                    store,
                    "SELECT selection_json FROM sqb_runs WHERE run_id=$1",
                    vec![Parameter::Id(own.run_id)],
                )
                .await[0]["selection_json"],
            ))
            .expect("selection");
            assert_eq!(
                selection, test_case.expected_selection,
                "{}: orders_job's own retry still finds its failed node",
                test_case.description
            );
            completed += 1;
            close_test_store(fixture).await;
        });
    }
    assert_eq!(completed, 2, "both backends run");
}

#[test]
fn given_a_person_who_may_not_rerun_a_blocked_member_when_they_retry_the_upstream_then_the_whole_retry_is_denied()
 {
    const DENIED: &str = "control-plane operation denied: missing run.rerun permission for this target; granted by roles: operator, developer, admin";
    let test_cases = [
        ResumeDenialTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_refusal: DENIED,
        },
        ResumeDenialTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_refusal: DENIED,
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
            let started = start_group_case(
                store,
                (
                    "member_retry_resumes_blocked.json",
                    false,
                    rerun_only(&["customers"]),
                ),
            )
            .await;
            let (limits, lease) = (BTreeMap::new(), &started.lease);
            let scope = (started.location_id, "development");
            let support = (&started.context, started.people.1);
            let mut first = claim_ready(store, &started).await;
            first.insert(
                started.staging.request.job_key.clone().unwrap_or_default(),
                started.staging.clone(),
            );
            finish(
                store,
                &first["loads_job"],
                (NodeOutcome::Failed, RunOutcome::Failed),
            )
            .await;
            advance_groups(store, lease, (&limits, scope))
                .await
                .expect("advance after the load fails");
            let blocked = claim_ready(store, &started).await;
            let _ = finish_as_executed(store, (&blocked["orders_job"], RunOutcome::Failed)).await;
            advance_groups(store, lease, (&limits, scope))
                .await
                .expect("advance after orders_job ends");

            let request = member_retry(&started, ("loads_job", RetryMemberScope::UnfinishedNodes));
            assert_eq!(
                refusal(request_member_retry(store, support, &request).await),
                test_case.expected_refusal,
                "{}: the resume of orders_job needs run.rerun on it",
                test_case.description
            );
            assert_eq!(
                rows(
                    store,
                    "SELECT run_id FROM sqb_runs WHERE parent_run_id=$1 AND job_key IN ('loads_job', 'orders_job')",
                    vec![Parameter::Id(started.group)],
                )
                .await
                .len(),
                2,
                "{}: neither the load's retry nor orders_job's resume is queued",
                test_case.description
            );
            completed += 1;
            close_test_store(fixture).await;
        });
    }
    assert_eq!(completed, 2, "both backends run");
}

#[test]
fn given_a_member_whose_own_retry_left_a_skip_on_its_earlier_attempt_when_a_person_retries_the_upstream_then_every_skip_resumes()
 {
    let test_cases = [
        MemberRetryScopeTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            scope: RetryMemberScope::UnfinishedNodes,
            fixture: "member_retry_request.json",
            outcomes: (NodeOutcome::Failed, NodeOutcome::Success),
            expected_selection: &["inventory", "orders"],
        },
        MemberRetryScopeTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            scope: RetryMemberScope::UnfinishedNodes,
            fixture: "member_retry_request.json",
            outcomes: (NodeOutcome::Failed, NodeOutcome::Success),
            expected_selection: &["inventory", "orders"],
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
            let started = start_group_case(
                store,
                ("member_retry_resumes_superseded.json", false, view_only()),
            )
            .await;
            let (limits, lease) = (BTreeMap::new(), &started.lease);
            let scope = (started.location_id, "development");
            let admin = (&started.context, started.people.0);
            let (_, blocked) = fail_load(store, &started).await;
            for change in [
                RunChange::Started,
                skipped_because("inventory", "customers"),
                node_finished("orders", NodeOutcome::Failed),
                RunChange::Finished {
                    outcome: RunOutcome::Failed,
                    reason: "orders failed".into(),
                    reason_code: None,
                    exit_code: Some(1),
                    help: None,
                },
            ] {
                report(store, &blocked["orders_job"], change).await;
            }
            advance_groups(store, lease, (&limits, scope))
                .await
                .expect("advance after orders_job ends");
            let own = member_retry(&started, ("orders_job", RetryMemberScope::UnfinishedNodes));
            assert!(
                request_member_retry(store, admin, &own)
                    .await
                    .expect("retry orders_job"),
                "{}: orders_job's own retry is queued",
                test_case.description
            );
            let second = claim_ready(store, &started).await;
            assert_eq!(
                finish_as_executed(store, (&second["orders_job"], RunOutcome::Failed)).await,
                BTreeMap::from([("orders".to_owned(), "customers".to_owned())]),
                "{}: attempt 2 builds only orders, and skips it because of customers",
                test_case.description
            );
            advance_groups(store, lease, (&limits, scope))
                .await
                .expect("advance after attempt 2 ends");

            let upstream = member_retry(&started, ("loads_job", test_case.scope));
            assert!(
                request_member_retry(store, admin, &upstream)
                    .await
                    .expect("retry the load"),
                "{}: the load's retry is queued",
                test_case.description
            );
            let resumed = rows(
                store,
                "SELECT selection_json, rerun_of_run_id FROM sqb_runs WHERE run_id=$1",
                vec![Parameter::Id(Uuid::new_v5(
                    &upstream.run_id,
                    b"resume/orders_job",
                ))],
            )
            .await;
            let selection: Vec<String> =
                serde_json::from_value(json_column(&resumed[0]["selection_json"]))
                    .expect("selection");
            assert_eq!(
                (selection, resumed[0]["rerun_of_run_id"].as_str()),
                (
                    test_case
                        .expected_selection
                        .iter()
                        .map(|key| (*key).to_owned())
                        .collect(),
                    Some(own.run_id.to_string().as_str())
                ),
                "{}: attempt 3 resumes inventory's skip from attempt 1 and orders' from attempt 2",
                test_case.description
            );
            completed += 1;
            close_test_store(fixture).await;
        });
    }
    assert_eq!(completed, 2, "both backends run");
}

#[test]
fn given_a_blocked_member_still_running_when_a_person_retries_the_upstream_then_what_it_skips_resumes_when_it_ends()
 {
    let test_cases = [
        MemberRetryScopeTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            scope: RetryMemberScope::UnfinishedNodes,
            fixture: "member_retry_request.json",
            outcomes: (NodeOutcome::Failed, NodeOutcome::Success),
            expected_selection: &["inventory", "orders"],
        },
        MemberRetryScopeTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            scope: RetryMemberScope::UnfinishedNodes,
            fixture: "member_retry_request.json",
            outcomes: (NodeOutcome::Failed, NodeOutcome::Success),
            expected_selection: &["inventory", "orders"],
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
            let started = start_group_case(
                store,
                ("member_retry_resumes_running.json", false, view_only()),
            )
            .await;
            let (limits, lease) = (BTreeMap::new(), &started.lease);
            let scope = (started.location_id, "development");
            let admin = (&started.context, started.people.0);
            let (first, blocked) = fail_load(store, &started).await;
            let running = &blocked["orders_job"];
            report(store, running, RunChange::Started).await;
            report(store, running, skipped_because("inventory", "customers")).await;

            let upstream = member_retry(&started, ("loads_job", test_case.scope));
            assert!(
                request_member_retry(store, admin, &upstream)
                    .await
                    .expect("retry the load"),
                "{}: the load's retry is queued while orders_job runs",
                test_case.description
            );
            let resume_id = Uuid::new_v5(&upstream.run_id, b"resume/orders_job");
            let held = rows(
                store,
                "SELECT run_id FROM sqb_runs WHERE run_id=$1",
                vec![Parameter::Id(resume_id)],
            )
            .await;
            assert!(
                held.is_empty(),
                "{}: orders_job's next attempt waits for it to end",
                test_case.description
            );
            report(store, running, skipped_because("orders", "customers")).await;
            report(
                store,
                running,
                RunChange::Finished {
                    outcome: RunOutcome::Failed,
                    reason: "worker finished".into(),
                    reason_code: None,
                    exit_code: Some(0),
                    help: None,
                },
            )
            .await;
            let ended = rows(
                store,
                "SELECT status FROM sqb_runs WHERE run_id=$1",
                vec![Parameter::Id(running.request.run_id)],
            )
            .await;
            let blocked_events = rows(
                store,
                "SELECT event_id FROM recall_events WHERE event_type='platform_run_blocked'",
                vec![],
            )
            .await;
            assert_eq!(
                (ended[0]["status"].as_str(), blocked_events.len()),
                (Some("blocked"), 0),
                "{}: an attempt that ends blocked with its next attempt already queued raises no run_blocked",
                test_case.description
            );
            let transaction = begin(store, TransactionMode::Read).await.expect("begin");
            let (transaction, RunListing { runs: queued, .. }) =
                list_runs_in(transaction, scope, RunsListing::Queue(20))
                    .await
                    .expect("queue");
            commit(transaction).await.expect("commit");
            let resumed = queued
                .iter()
                .find(|record| record.job_key.as_deref() == Some("orders_job"))
                .expect("orders_job's next attempt is queued once it ends");
            assert_eq!(
                (
                    resumed.run_id,
                    resumed.member_attempt,
                    resumed.queue.as_ref().expect("queue state").waits.clone()
                ),
                (
                    resume_id,
                    Some(2),
                    vec![QueueWait::UpstreamJob {
                        run_id: upstream.run_id,
                        job_key: "loads_job".into(),
                        attempt: Some(2),
                    }]
                ),
                "{}: orders_job's attempt 2 waits for the load's",
                test_case.description
            );
            advance_groups(store, lease, (&limits, scope))
                .await
                .expect("advance after orders_job ends");
            let retried = claim_ready(store, &started).await;
            finish(
                store,
                &retried["loads_job"],
                (NodeOutcome::Success, RunOutcome::Success),
            )
            .await;
            advance_groups(store, lease, (&limits, scope))
                .await
                .expect("advance after the load's retry");
            let resumed = claim_ready(store, &started).await;
            assert_eq!(
                (
                    resumed["orders_job"]
                        .request
                        .selection
                        .iter()
                        .map(String::as_str)
                        .collect::<Vec<_>>(),
                    finish_as_executed(store, (&resumed["orders_job"], RunOutcome::Success)).await
                ),
                (test_case.expected_selection.to_vec(), BTreeMap::new()),
                "{}: attempt 2 builds what orders_job skipped, and skips nothing",
                test_case.description
            );
            finish(
                store,
                &first["products_job"],
                (NodeOutcome::Success, RunOutcome::Success),
            )
            .await;
            for _ in 0..2 {
                advance_groups(store, lease, (&limits, scope))
                    .await
                    .expect("finish group");
            }
            let runs = list_runs(store, scope, 100).await.expect("runs").runs;
            assert_eq!(
                (
                    runs.iter()
                        .find(|record| record.run_id == started.group)
                        .expect("group")
                        .status,
                    messages_of(store, admin, (scope.0, started.group))
                        .await
                        .iter()
                        .any(|message| message
                            == "orders_job resumes after loads_job's retry, requested by orders-admin (attempt 2)")
                ),
                (RunStatus::Success, true),
                "{}: the group succeeds on the latest attempts and says why orders_job ran again",
                test_case.description
            );
            completed += 1;
            close_test_store(fixture).await;
        });
    }
    assert_eq!(completed, 2, "both backends run");
}

#[test]
fn given_a_person_who_may_not_rerun_a_running_blocked_member_when_they_retry_the_upstream_then_the_whole_retry_is_denied()
 {
    const DENIED: &str = "control-plane operation denied: missing run.rerun permission for this target; granted by roles: operator, developer, admin";
    let test_cases = [
        ResumeDenialTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_refusal: DENIED,
        },
        ResumeDenialTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_refusal: DENIED,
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
            let started = start_group_case(
                store,
                (
                    "member_retry_resumes_running.json",
                    false,
                    rerun_only(&["customers"]),
                ),
            )
            .await;
            let support = (&started.context, started.people.1);
            let (_, blocked) = fail_load(store, &started).await;
            report(store, &blocked["orders_job"], RunChange::Started).await;

            let request = member_retry(&started, ("loads_job", RetryMemberScope::UnfinishedNodes));
            assert_eq!(
                refusal(request_member_retry(store, support, &request).await),
                test_case.expected_refusal,
                "{}: resuming the running orders_job needs run.rerun on it",
                test_case.description
            );
            assert_eq!(
                (
                    rows(
                        store,
                        "SELECT run_id FROM sqb_runs WHERE parent_run_id=$1 AND job_key IN ('loads_job', 'orders_job')",
                        vec![Parameter::Id(started.group)],
                    )
                    .await
                    .len(),
                    rows(
                        store,
                        "SELECT event_id FROM recall_events WHERE event_type='run_member_resume_held'",
                        Vec::new(),
                    )
                    .await
                    .len()
                ),
                (2, 0),
                "{}: no retry is queued and no resume is held",
                test_case.description
            );
            completed += 1;
            close_test_store(fixture).await;
        });
    }
    assert_eq!(completed, 2, "both backends run");
}

#[test]
fn given_a_running_member_blocked_by_two_failures_when_a_person_retries_both_then_it_resumes_once_with_both_parts()
 {
    let test_cases = [
        MemberRetryScopeTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            scope: RetryMemberScope::UnfinishedNodes,
            fixture: "member_retry_request.json",
            outcomes: (NodeOutcome::Failed, NodeOutcome::Success),
            expected_selection: &["inventory", "orders"],
        },
        MemberRetryScopeTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            scope: RetryMemberScope::UnfinishedNodes,
            fixture: "member_retry_request.json",
            outcomes: (NodeOutcome::Failed, NodeOutcome::Success),
            expected_selection: &["inventory", "orders"],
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
            let started = start_group_case(
                store,
                (
                    "member_retry_resumes_running_twice.json",
                    false,
                    view_only(),
                ),
            )
            .await;
            let scope = (started.location_id, "development");
            let admin = (&started.context, started.people.0);
            let (first, _) = fail_load(store, &started).await;
            finish(
                store,
                &first["products_job"],
                (NodeOutcome::Failed, RunOutcome::Failed),
            )
            .await;
            advance_groups(store, &started.lease, (&BTreeMap::new(), scope))
                .await
                .expect("advance after products fails");
            let blocked = claim_ready(store, &started).await;
            let running = &blocked["orders_job"];
            report(store, running, RunChange::Started).await;
            let load = member_retry(&started, ("loads_job", test_case.scope));
            let products = member_retry(&started, ("products_job", test_case.scope));
            for request in [&load, &products] {
                assert!(
                    request_member_retry(store, admin, request)
                        .await
                        .expect("retry"),
                    "{}: {} is retried while orders_job runs",
                    test_case.description,
                    request.job_key
                );
            }
            for change in [
                skipped_because("inventory", "products"),
                skipped_because("orders", "customers"),
                RunChange::Finished {
                    outcome: RunOutcome::Failed,
                    reason: "worker finished".into(),
                    reason_code: None,
                    exit_code: None,
                    help: None,
                },
            ] {
                report(store, running, change).await;
            }
            let next = rows(
                store,
                "SELECT run_id, selection_json FROM sqb_runs WHERE rerun_of_run_id=$1",
                vec![Parameter::Id(running.request.run_id)],
            )
            .await;
            let selections: Vec<(String, Vec<String>)> = next
                .iter()
                .map(|row| {
                    (
                        row["run_id"].as_str().unwrap_or_default().to_owned(),
                        serde_json::from_value(json_column(&row["selection_json"]))
                            .expect("selection"),
                    )
                })
                .collect();
            assert_eq!(
                selections,
                vec![(
                    Uuid::new_v5(&load.run_id, b"resume/orders_job").to_string(),
                    test_case
                        .expected_selection
                        .iter()
                        .map(|key| (*key).to_owned())
                        .collect()
                )],
                "{}: one next attempt builds both nodes",
                test_case.description
            );
            let messages = messages_of(store, admin, (scope.0, started.group)).await;
            assert_eq!(
                ["loads_job", "products_job"].map(|upstream| messages.iter().any(|message| {
                    *message
                        == format!(
                            "orders_job resumes after {upstream}'s retry, requested by orders-admin (attempt 2)"
                        )
                })),
                [true, true],
                "{}: the group run names both retries the attempt follows",
                test_case.description
            );
            completed += 1;
            close_test_store(fixture).await;
        });
    }
    assert_eq!(completed, 2, "both backends run");
}

#[test]
fn given_a_member_its_skip_policy_ended_when_a_person_retries_the_failed_upstream_and_it_succeeds_then_the_member_runs_again()
 {
    let test_cases = [
        SkippedMemberResumeTestCase {
            description: "SQLite, a node of the load failed",
            backend: Backend::Sqlite,
            upstream_failure: (NodeOutcome::Failed, RunOutcome::Failed),
            expected_outcome: (true, RunStatus::Success, None),
        },
        SkippedMemberResumeTestCase {
            description: "PostgreSQL, a node of the load failed",
            backend: Backend::Postgres,
            upstream_failure: (NodeOutcome::Failed, RunOutcome::Failed),
            expected_outcome: (true, RunStatus::Success, None),
        },
        SkippedMemberResumeTestCase {
            description: "SQLite, the load's nodes built and its run failed",
            backend: Backend::Sqlite,
            upstream_failure: (NodeOutcome::Success, RunOutcome::Failed),
            expected_outcome: (true, RunStatus::Success, None),
        },
        SkippedMemberResumeTestCase {
            description: "PostgreSQL, the load's nodes built and its run failed",
            backend: Backend::Postgres,
            upstream_failure: (NodeOutcome::Success, RunOutcome::Failed),
            expected_outcome: (true, RunStatus::Success, None),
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
            let started = start_group_case(
                store,
                ("member_retry_resumes_skipped.json", false, view_only()),
            )
            .await;
            let (limits, lease) = (BTreeMap::new(), &started.lease);
            let scope = (started.location_id, "development");
            let admin = (&started.context, started.people.0);
            let mut first = claim_ready(store, &started).await;
            first.insert(
                started.staging.request.job_key.clone().unwrap_or_default(),
                started.staging.clone(),
            );
            finish(store, &first["loads_job"], test_case.upstream_failure).await;
            advance_groups(store, lease, (&limits, scope))
                .await
                .expect("advance after the load fails");
            let runs = list_runs(store, scope, 100).await.expect("runs").runs;
            assert_eq!(
                runs.iter()
                    .find(|record| record.job_key.as_deref() == Some("orders_job"))
                    .map(|record| record.status),
                Some(RunStatus::Skipped),
                "{}: orders_job ends skipped without running",
                test_case.description
            );
            let request = member_retry(&started, ("loads_job", RetryMemberScope::WholeJob));
            assert!(
                request_member_retry(store, admin, &request)
                    .await
                    .expect("retry"),
                "{}: queued",
                test_case.description
            );
            let retried = claim_ready(store, &started).await;
            finish(
                store,
                &retried["loads_job"],
                (NodeOutcome::Success, RunOutcome::Success),
            )
            .await;
            advance_groups(store, lease, (&limits, scope))
                .await
                .expect("advance after the load's retry");
            let resumed = claim_ready(store, &started).await;
            for orders in resumed.get("orders_job").into_iter() {
                finish(store, orders, (NodeOutcome::Success, RunOutcome::Success)).await;
            }
            finish(
                store,
                &first["products_job"],
                (NodeOutcome::Success, RunOutcome::Success),
            )
            .await;
            for _ in 0..2 {
                advance_groups(store, lease, (&limits, scope))
                    .await
                    .expect("finish group");
            }
            let runs = list_runs(store, scope, 100).await.expect("runs").runs;
            let group = runs
                .iter()
                .find(|record| record.run_id == started.group)
                .expect("group");
            assert_eq!(
                (
                    resumed.contains_key("orders_job"),
                    group.status,
                    group.reason_code
                ),
                test_case.expected_outcome,
                "{}: orders_job runs again once the load recovers, and the group ends on the latest attempts",
                test_case.description
            );
            completed += 1;
            close_test_store(fixture).await;
        });
    }
    assert_eq!(completed, 4, "both backends run");
}
