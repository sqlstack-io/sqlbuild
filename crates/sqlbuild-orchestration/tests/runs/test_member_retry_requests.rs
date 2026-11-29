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
use crate::runs::models::{
    NodeOutcome, QueueWait, RetryMemberScope, RunChange, RunOutcome, RunStatus,
};
use crate::runs::models::{RerunRequest, RetryMemberRequest};
use crate::runs::tests::claim_helpers::{finish, wait_out_retry_delay};
use crate::runs::tests::helpers::rows;
use crate::runs::tests::retry_helpers::{
    member_retry, messages_of, node_finished, refusal, report, rerun_only, retries_of,
    start_member_retry_group, view_only,
};
use crate::runs::tests::test_types::{
    MemberRetryRefusalTestCase, MemberRetryScopeTestCase, NodeLimitedMemberRetryTestCase,
    ReplacedMemberRetryTestCase, RerunGroupMemberRetryTestCase, UnstartedMemberRetryTestCase,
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
            assert_eq!(
                (applied, replayed),
                (true, false),
                "{}: the same request queues one attempt",
                test_case.description
            );
            let transaction = begin(store, TransactionMode::Read).await.expect("begin");
            let (transaction, queued) = list_runs_in(transaction, scope, RunsListing::Queue(20))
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
            let runs = list_runs(store, scope, 100).await.expect("runs");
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
            expected_selection: &["customers", "inventory"],
        },
        MemberRetryScopeTestCase {
            description: "PostgreSQL unfinished nodes",
            backend: Backend::Postgres,
            scope: RetryMemberScope::UnfinishedNodes,
            expected_selection: &["customers", "inventory"],
        },
        MemberRetryScopeTestCase {
            description: "SQLite whole job",
            backend: Backend::Sqlite,
            scope: RetryMemberScope::WholeJob,
            expected_selection: &["customers", "inventory", "products"],
        },
        MemberRetryScopeTestCase {
            description: "PostgreSQL whole job",
            backend: Backend::Postgres,
            scope: RetryMemberScope::WholeJob,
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
            for change in [
                RunChange::Started,
                node_finished("customers", NodeOutcome::Failed),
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
                },
                node_finished("products", NodeOutcome::Success),
                RunChange::Finished {
                    outcome: RunOutcome::Failed,
                    reason: "customers failed".into(),
                    exit_code: Some(1),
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
    assert_eq!(completed, 4, "both backends run");
}

#[test]
fn given_a_group_run_when_a_person_retries_a_member_it_cannot_then_each_request_is_refused_without_a_new_attempt()
 {
    let expected_refusals = [
        "invalid control-plane data: staging_job is still queued or running",
        "invalid control-plane data: marts_job is still queued or running",
        "invalid control-plane data: inventory_job is not a member of this group run",
        "control-plane operation denied: missing run.rerun permission for this target",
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
                ("staging_job", admin),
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
                    exit_code: Some(1),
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
        "control-plane operation denied: missing run.rerun permission for this target",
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
                    exit_code: Some(1),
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
                group_run_id: rerun,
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
