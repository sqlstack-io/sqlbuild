//! A member job's `[retry]` reruns it inside its group run while the members that depend on it wait.

use crate::authorization::models::Action;
use crate::runs::models::SqlRunHost;
use dagnet_server::runs::main::execution::advance_groups::advance_groups;
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use std::collections::{BTreeMap, BTreeSet};

use serde_json::json;
use uuid::Uuid;

use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::_helpers::lifecycle::reads::list_runs_in;
use crate::runs::main::requests::request_member_retry::request_member_retry;
use crate::runs::main::{
    execution::run_execution::run_execution, listings::list_runs::list_runs,
    requests::request_job_run::request_job_run,
};
use crate::runs::models::JobRunRequest;
use crate::runs::models::RunListing;
use crate::runs::tests::claim_helpers::{finish, wait_out_retry_delay};
use crate::runs::tests::helpers::{rows, snapshot};
use crate::runs::tests::retry_helpers::{
    claim_ready, retries_of, run_record, start_group_case, view_only,
};
use crate::runs::tests::test_types::{
    GroupMemberRetryTestCase, GroupRetrySweepTestCase, MemberRetryBudgetTestCase,
    RetryWriterCostTestCase,
};
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_auth::access::main::people::bootstrap_user::bootstrap_user;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::groups::models::{QueueWait, RunStatus};
use dagnet_server::lost_runs::models::StaleClaimTimeout;
use dagnet_server::runs::main::lifecycle::run_family_in::run_family_in;
use dagnet_server::runs::main::person::read_person_run_events::read_person_run_events;
use dagnet_server::runs::models::NodeOutcome;
use dagnet_server::runs::models::RunOutcome;
use dagnet_server::runs::models::{RetryMemberRequest, RetryMemberScope};
use dagnet_server::runs::types::RunsListing;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{Parameter, TransactionMode};

#[test]
fn given_a_member_with_retry_when_it_fails_in_a_group_then_it_retries_inside_the_group_while_dependents_wait()
 {
    let test_cases = [
        GroupMemberRetryTestCase {
            description: "SQLite member retry",
            backend: Backend::Sqlite,
            first_outcome: NodeOutcome::Failed,
            delay_seconds: 900,
            expected_messages: &[
                "staging_job failed, retrying in 15 min (attempt 2 of 3)",
                "staging_job succeeded on attempt 2",
            ],
        },
        GroupMemberRetryTestCase {
            description: "PostgreSQL member retry",
            backend: Backend::Postgres,
            first_outcome: NodeOutcome::Failed,
            delay_seconds: 0,
            expected_messages: &[
                "staging_job failed, retrying now (attempt 2 of 3)",
                "staging_job succeeded on attempt 2",
            ],
        },
        GroupMemberRetryTestCase {
            description: "SQLite member retry of a node its stopped worker cancelled",
            backend: Backend::Sqlite,
            first_outcome: NodeOutcome::Cancelled,
            delay_seconds: 0,
            expected_messages: &[
                "staging_job failed, retrying now (attempt 2 of 3)",
                "staging_job succeeded on attempt 2",
            ],
        },
        GroupMemberRetryTestCase {
            description: "PostgreSQL member retry of a node its stopped worker cancelled",
            backend: Backend::Postgres,
            first_outcome: NodeOutcome::Cancelled,
            delay_seconds: 0,
            expected_messages: &[
                "staging_job failed, retrying now (attempt 2 of 3)",
                "staging_job succeeded on attempt 2",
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
            let location = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            let mut input = snapshot(location);
            input.nodes.get_mut("orders").expect("orders").definition["deps"] =
                json!(["customers"]);
            input.documents.insert("jobs".into(), json!({
                "staging_job": {"description": "Stage customers", "selection": ["customers"],
                    "on_failure": {"retries": 2, "retry_delay_seconds": test_case.delay_seconds}},
                "marts_job": {"description": "Build orders", "selection": ["orders"]}
            }));
            input.documents.insert(
                "groups".into(),
                json!({"nightly_job_group": {
                    "description": "Stage then build orders", "selection": ["customers", "orders"],
                    "jobs": {"staging_job": [], "marts_job": ["staging_job"]}
                }}),
            );
            publish_snapshot(store, &input).await.expect("publish");
            let context = AuditContext {
                actor: "test-operator".into(),
                granting_role: "control-store-owner".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            let group = Uuid::now_v7();
            request_job_run(
                store,
                (&context, None),
                &JobRunRequest {
                    run_id: group,
                    location_id: location,
                    target: "development".into(),
                    job_key: "nightly_job_group".into(),
                    reason: "Build the nightly group".into(),
                    priority: 0,
                    window: None,
                    full_refresh: false,
                    select: Vec::new(),
                    exclude: Vec::new(),
                },
            )
            .await
            .expect("request group");
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let limits = BTreeMap::new();
            let scope = (location, "development");
            advance_groups::<SqlRunHost>(store, &lease, (&limits, scope))
                .await
                .expect("start group");
            let first = claim_next_run::<SqlRunHost>(store, &lease, &limits, Some(scope))
                .await
                .expect("claim staging")
                .expect("staging ready");
            finish(store, &first, (test_case.first_outcome, RunOutcome::Failed)).await;
            advance_groups::<SqlRunHost>(store, &lease, (&limits, scope))
                .await
                .expect("advance after the failure");

            let alerts = rows(
                store,
                "SELECT event_id FROM recall_events WHERE event_type='platform_run_failed'",
                vec![],
            )
            .await;
            assert!(
                alerts.is_empty(),
                "{}: a member that will retry raises no failure alert: {alerts:?}",
                test_case.description
            );
            let transaction = begin(store, TransactionMode::Read).await.expect("begin");
            let (transaction, RunListing { runs: queued, .. }) =
                list_runs_in(transaction, scope, RunsListing::Queue(20))
                    .await
                    .expect("queue");
            commit(transaction).await.expect("commit");
            let retry = queued
                .iter()
                .find(|record| record.job_key.as_deref() == Some("staging_job"))
                .expect("queued retry");
            assert_eq!(
                (
                    retry.parent_run_id,
                    retry.rerun_of_run_id,
                    retry.member_attempt
                ),
                (Some(group), Some(first.request.run_id), Some(2)),
                "{}: the retry is another child of the same group run",
                test_case.description
            );
            let marts = queued
                .iter()
                .find(|record| record.job_key.as_deref() == Some("marts_job"))
                .expect("waiting dependent");
            assert_eq!(
                marts.queue.as_ref().expect("queue state").waits,
                vec![QueueWait::UpstreamJob {
                    run_id: retry.run_id,
                    job_key: "staging_job".into(),
                    attempt: Some(2),
                }],
                "{}: the dependent waits for the retrying member instead of skipping",
                test_case.description
            );
            let runs = list_runs(store, scope, 100).await.expect("runs").runs;
            assert_eq!(
                runs.iter()
                    .find(|record| record.run_id == group)
                    .expect("group")
                    .status,
                RunStatus::Running,
                "{}: the group keeps running",
                test_case.description
            );
            // A run's page lists it with the runs beside it: a group run with all its members, a member
            // with its group and its retry, and not its fellow members.
            let around = |run_id| async move {
                let transaction = begin(store, TransactionMode::Read).await.expect("begin");
                let (transaction, family) =
                    run_family_in::<SqlRunHost>(transaction, scope, (run_id, None))
                        .await
                        .expect("family");
                commit(transaction).await.expect("commit");
                family
                    .expect("run in its family")
                    .run_ids
                    .into_iter()
                    .collect::<std::collections::BTreeSet<_>>()
            };
            assert_eq!(
                around(group).await,
                runs.iter()
                    .filter(|r| r.run_id == group || r.parent_run_id == Some(group))
                    .map(|r| r.run_id)
                    .collect(),
                "{}: a group run with every member",
                test_case.description
            );
            assert_eq!(
                around(first.request.run_id).await,
                [first.request.run_id, group, retry.run_id].into(),
                "{}: a member with its group and its retry only",
                test_case.description
            );

            wait_out_retry_delay(
                store,
                (&lease, (&limits, scope)),
                (retry.run_id, test_case.delay_seconds),
                test_case.description,
            )
            .await;
            let second = claim_next_run::<SqlRunHost>(store, &lease, &limits, Some(scope))
                .await
                .expect("claim retry")
                .expect("retry ready");
            assert_eq!(second.request.run_id, retry.run_id);
            assert_eq!(second.request.selection, ["customers".to_owned()].into());
            finish(store, &second, (NodeOutcome::Success, RunOutcome::Success)).await;
            advance_groups::<SqlRunHost>(store, &lease, (&limits, scope))
                .await
                .expect("advance after the retry");
            let dependent = claim_next_run::<SqlRunHost>(store, &lease, &limits, Some(scope))
                .await
                .expect("claim dependent")
                .expect("dependent ready");
            assert_eq!(dependent.request.job_key.as_deref(), Some("marts_job"));
            let execution = run_execution(
                store,
                (dependent.request.run_id, dependent.claim_id),
                StaleClaimTimeout::default(),
            )
            .await
            .expect("execution")
            .expect("claimed");
            assert!(
                crate::runs::tests::helpers::core_skips(store, &execution)
                    .await
                    .is_empty(),
                "{}: the dependent builds everything once the retry succeeded",
                test_case.description
            );
            finish(
                store,
                &dependent,
                (NodeOutcome::Success, RunOutcome::Success),
            )
            .await;
            for _ in 0..2 {
                advance_groups::<SqlRunHost>(store, &lease, (&limits, scope))
                    .await
                    .expect("finish group");
            }
            let runs = list_runs(store, scope, 100).await.expect("runs").runs;
            assert_eq!(
                runs.iter()
                    .find(|record| record.run_id == group)
                    .expect("group")
                    .status,
                RunStatus::Success,
                "{}: the group succeeds on the member's final outcome",
                test_case.description
            );
            let admin = bootstrap_user(store, &context, "orders-admin")
                .await
                .expect("administrator");
            let events = read_person_run_events::<Action, SqlRunHost>(
                store,
                (&context, admin),
                ((location, "development", group), (0, 1000, &[])),
                DefaultRole::None,
            )
            .await
            .expect("group events")
            .expect("group run");
            let messages: Vec<&str> = events
                .iter()
                .filter_map(|event| event.message.as_deref())
                .collect();
            assert_eq!(
                messages, test_case.expected_messages,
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
fn given_a_group_run_that_fails_when_its_retry_policy_sweeps_then_each_retry_reruns_only_the_failed_member_until_it_recovers_or_the_budget_is_spent()
 {
    const FAILED: (NodeOutcome, RunOutcome) = (NodeOutcome::Failed, RunOutcome::Failed);
    const SUCCESS: (NodeOutcome, RunOutcome) = (NodeOutcome::Success, RunOutcome::Success);
    let orders_only = || {
        BTreeMap::from([(
            "marts_job".to_owned(),
            BTreeSet::from(["orders".to_owned()]),
        )])
    };
    let test_cases = [
        GroupRetrySweepTestCase {
            description: "SQLite: the first retry recovers",
            backend: Backend::Sqlite,
            retry_outcomes: vec![SUCCESS],
            expected_retries: vec![(orders_only(), RunStatus::Success, 0)],
        },
        GroupRetrySweepTestCase {
            description: "SQLite: every retry fails until the second, the last",
            backend: Backend::Sqlite,
            retry_outcomes: vec![FAILED, FAILED],
            expected_retries: vec![
                (orders_only(), RunStatus::Failed, 1),
                (orders_only(), RunStatus::Failed, 0),
            ],
        },
        GroupRetrySweepTestCase {
            description: "PostgreSQL: the first retry recovers",
            backend: Backend::Postgres,
            retry_outcomes: vec![SUCCESS],
            expected_retries: vec![(orders_only(), RunStatus::Success, 0)],
        },
        GroupRetrySweepTestCase {
            description: "PostgreSQL: every retry fails until the second, the last",
            backend: Backend::Postgres,
            retry_outcomes: vec![FAILED, FAILED],
            expected_retries: vec![
                (orders_only(), RunStatus::Failed, 1),
                (orders_only(), RunStatus::Failed, 0),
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
            let started =
                start_group_case(store, ("group_retry_sweep.json", false, view_only())).await;
            let (limits, lease) = (BTreeMap::new(), &started.lease);
            let scope = (started.location_id, "development");
            finish(store, &started.staging, SUCCESS).await;
            advance_groups::<SqlRunHost>(store, lease, (&limits, scope))
                .await
                .expect("advance after staging");
            for (job, claim) in claim_ready(store, &started).await {
                let outcome = [SUCCESS, FAILED][usize::from(job == "marts_job")];
                finish(store, &claim, outcome).await;
            }
            for _ in 0..2 {
                advance_groups::<SqlRunHost>(store, lease, (&limits, scope))
                    .await
                    .expect("finish group");
            }
            assert_eq!(
                (
                    run_record(store, &started, started.group).await.status,
                    retries_of(store, started.group).await.len()
                ),
                (RunStatus::Failed, 1),
                "{}: the failed group queues one retry",
                test_case.description
            );

            let mut current = started.group;
            let mut retries = Vec::new();
            for outcome in &test_case.retry_outcomes {
                let retry = Uuid::new_v5(&current, b"retry");
                assert_eq!(
                    retries_of(store, current).await.len(),
                    1,
                    "{}: the failed attempt queued the next retry",
                    test_case.description
                );
                advance_groups::<SqlRunHost>(store, lease, (&limits, scope))
                    .await
                    .expect("advance during the delay");
                assert_eq!(
                    (
                        run_record(store, &started, retry).await.status,
                        claim_next_run::<SqlRunHost>(store, lease, &limits, Some(scope))
                            .await
                            .expect("claim during the delay")
                            .is_none()
                    ),
                    (RunStatus::Queued, true),
                    "{}: the retry stays queued and starts nothing during its delay",
                    test_case.description
                );
                wait_out_retry_delay(
                    store,
                    (lease, (&limits, scope)),
                    (retry, 600),
                    "group retry",
                )
                .await;
                advance_groups::<SqlRunHost>(store, lease, (&limits, scope))
                    .await
                    .expect("start the retry");
                assert_eq!(
                    run_record(store, &started, retry).await.status,
                    RunStatus::Running,
                    "{}: the retry starts once its delay has passed",
                    test_case.description
                );
                let members = rows(
                    store,
                    "SELECT run_id FROM sqb_runs WHERE parent_run_id=$1",
                    vec![Parameter::Id(retry)],
                )
                .await;
                for member in members {
                    let run_id: Uuid = member["run_id"]
                        .as_str()
                        .and_then(|id| id.parse().ok())
                        .expect("member run");
                    wait_out_retry_delay(
                        store,
                        (lease, (&limits, scope)),
                        (run_id, 600),
                        "a retry's member waits with it",
                    )
                    .await;
                }
                let claimed = claim_ready(store, &started).await;
                for claim in claimed.values() {
                    finish(store, claim, *outcome).await;
                }
                for _ in 0..2 {
                    advance_groups::<SqlRunHost>(store, lease, (&limits, scope))
                        .await
                        .expect("finish the retry");
                }
                retries.push((
                    claimed
                        .iter()
                        .map(|(job, claim)| (job.clone(), claim.request.selection.clone()))
                        .collect::<BTreeMap<_, _>>(),
                    run_record(store, &started, retry).await.status,
                    retries_of(store, retry).await.len(),
                ));
                current = retry;
            }
            assert_eq!(
                retries, test_case.expected_retries,
                "{}",
                test_case.description
            );
            completed += 1;
            close_test_store(fixture).await;
        });
    }
    assert_eq!(completed, 4, "every case runs on both backends");
}

#[test]
fn given_a_member_with_one_retry_in_a_group_run_when_it_fails_once_then_only_its_own_retries_count_and_the_group_run_ends()
 {
    const FAILED: (NodeOutcome, RunOutcome) = (NodeOutcome::Failed, RunOutcome::Failed);
    const SUCCESS: (NodeOutcome, RunOutcome) = (NodeOutcome::Success, RunOutcome::Success);
    const RECOVERS: &[(&str, Option<u8>)] = &[("staging_job", Some(2)), ("marts_job", None)];
    let test_cases = [
        MemberRetryBudgetTestCase {
            description: "SQLite: a person's group run, where the member's retry recovers",
            backend: Backend::Sqlite,
            failed_group_runs: 0,
            retry_outcome: SUCCESS,
            marts_outcome: SUCCESS,
            expected_claims: RECOVERS,
            expected_group: RunStatus::Success,
        },
        MemberRetryBudgetTestCase {
            description: "SQLite: the group's own retry, where the member's retry recovers",
            backend: Backend::Sqlite,
            failed_group_runs: 1,
            retry_outcome: SUCCESS,
            marts_outcome: SUCCESS,
            expected_claims: RECOVERS,
            expected_group: RunStatus::Success,
        },
        MemberRetryBudgetTestCase {
            description: "SQLite: the group's own retry, where the member's retry fails too and the group run ends failed",
            backend: Backend::Sqlite,
            failed_group_runs: 1,
            retry_outcome: FAILED,
            marts_outcome: FAILED,
            expected_claims: RECOVERS,
            expected_group: RunStatus::Failed,
        },
        MemberRetryBudgetTestCase {
            description: "PostgreSQL: a person's group run, where the member's retry recovers",
            backend: Backend::Postgres,
            failed_group_runs: 0,
            retry_outcome: SUCCESS,
            marts_outcome: SUCCESS,
            expected_claims: RECOVERS,
            expected_group: RunStatus::Success,
        },
        MemberRetryBudgetTestCase {
            description: "PostgreSQL: the group's own retry, where the member's retry recovers",
            backend: Backend::Postgres,
            failed_group_runs: 1,
            retry_outcome: SUCCESS,
            marts_outcome: SUCCESS,
            expected_claims: RECOVERS,
            expected_group: RunStatus::Success,
        },
        MemberRetryBudgetTestCase {
            description: "PostgreSQL: the group's own retry, where the member's retry fails too and the group run ends failed",
            backend: Backend::Postgres,
            failed_group_runs: 1,
            retry_outcome: FAILED,
            marts_outcome: FAILED,
            expected_claims: RECOVERS,
            expected_group: RunStatus::Failed,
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
            let location = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            let mut input = snapshot(location);
            input.nodes.get_mut("orders").expect("orders").definition["deps"] =
                json!(["customers"]);
            let case: serde_json::Value = serde_json::from_str(
                &std::fs::read_to_string(
                    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                        .join("../../benchmarks/duckshop/edge_cases/orchestration")
                        .join("group_retry_member_budget.json"),
                )
                .expect("DuckShop case"),
            )
            .expect("orchestration case");
            input.documents.insert("jobs".into(), case["jobs"].clone());
            input
                .documents
                .insert("groups".into(), case["groups"].clone());
            publish_snapshot(store, &input).await.expect("publish");
            let context = AuditContext {
                actor: "test-operator".into(),
                granting_role: "control-store-owner".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            let first_group = Uuid::now_v7();
            request_job_run(
                store,
                (&context, None),
                &JobRunRequest {
                    run_id: first_group,
                    location_id: location,
                    target: "development".into(),
                    job_key: "nightly_job_group".into(),
                    reason: "Build the nightly group".into(),
                    priority: 0,
                    window: None,
                    full_refresh: false,
                    select: Vec::new(),
                    exclude: Vec::new(),
                },
            )
            .await
            .expect("request group");
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let limits = BTreeMap::new();
            let scope = (location, "development");
            let advance = || async {
                for _ in 0..3 {
                    advance_groups::<SqlRunHost>(store, &lease, (&limits, scope))
                        .await
                        .expect("advance");
                }
            };
            let next = || async {
                claim_next_run::<SqlRunHost>(store, &lease, &limits, Some(scope))
                    .await
                    .expect("claim")
            };
            advance().await;
            // Each earlier group run fails: staging and its one retry fail, and marts, held back, ends too.
            let mut group = first_group;
            for _ in 0..test_case.failed_group_runs {
                for job in ["staging_job", "staging_job", "marts_job"] {
                    let claim = next().await.expect("member ready");
                    assert_eq!(claim.request.job_key.as_deref(), Some(job));
                    finish(store, &claim, FAILED).await;
                    advance().await;
                }
                assert_eq!(
                    retries_of(store, group).await.len(),
                    1,
                    "{}: the failed group run queued its retry",
                    test_case.description
                );
                group = Uuid::new_v5(&group, b"retry");
            }
            // Marts's first try here is queued behind staging and was never retried: a person can't retry it.
            let admin = bootstrap_user(store, &context, "orders-admin")
                .await
                .expect("administrator");
            let refused = request_member_retry(
                store,
                (&context, admin),
                &RetryMemberRequest {
                    run_id: Uuid::now_v7(),
                    job_group_run_id: group,
                    job_key: "marts_job".into(),
                    scope: RetryMemberScope::WholeJob,
                    reason: "Retried from the web UI".into(),
                },
            )
            .await;
            let staging = next().await.expect("staging ready");
            assert_eq!(
                (
                    staging.request.parent_run_id,
                    staging.request.job_key.as_deref()
                ),
                (Some(group), Some("staging_job")),
                "{}: staging's first try in the group run",
                test_case.description
            );
            finish(store, &staging, FAILED).await;
            advance().await;
            // What the scheduler hands out next, each ended as the case says: the retry, then marts.
            let outcomes = BTreeMap::from([
                ("staging_job", test_case.retry_outcome),
                ("marts_job", test_case.marts_outcome),
            ]);
            let mut claimed: Vec<(String, Option<u8>)> = Vec::new();
            for _ in 0..3 {
                for claim in next().await.iter() {
                    let job = claim.request.job_key.clone().unwrap_or_default();
                    finish(store, claim, outcomes[job.as_str()]).await;
                    advance().await;
                    claimed.push((job, claim.request.member_attempt));
                }
            }
            let ended = list_runs(store, scope, 100)
                .await
                .expect("runs")
                .runs
                .into_iter()
                .find(|record| record.run_id == group)
                .expect("group listed")
                .status;
            assert_eq!(
                (format!("{refused:?}"), claimed, ended),
                (
                    format!(
                        "{:?}",
                        Err::<bool, _>(ControlError::Invalid(
                            "marts_job hasn't started yet".into()
                        ))
                    ),
                    test_case
                        .expected_claims
                        .iter()
                        .map(|(job, attempt)| ((*job).to_owned(), *attempt))
                        .collect::<Vec<_>>(),
                    test_case.expected_group
                ),
                "{}: only the member's own retries count, and the group run ends",
                test_case.description
            );
            completed += 1;
            close_test_store(fixture).await;
        });
    }
    assert_eq!(completed, 6, "both backends run");
}

#[test]
fn given_many_failed_members_when_retrying_the_seed_then_retry_writer_cost_is_bounded() {
    use crate::runs::tests::cost_budget_helpers::retry_writer_cost;

    let test_cases = [RetryWriterCostTestCase {
        description: "PostgreSQL, skipped and active members share the failed seed",
        members: (10, 64),
        expected_max_statements: 50,
        expected_max_hold: std::time::Duration::from_secs(2),
    }];
    for test_case in test_cases {
        let (small, large) = run(async {
            (
                Box::pin(retry_writer_cost(test_case.members.0)).await,
                Box::pin(retry_writer_cost(test_case.members.1)).await,
            )
        });
        eprintln!("{}: {small:?} vs {large:?}", test_case.description);
        assert!(
            large.0 == small.0
                && large.0 <= test_case.expected_max_statements
                && large.1.max(small.1) <= test_case.expected_max_hold,
            "{}: writer statements and hold: {small:?} vs {large:?}",
            test_case.description
        );
    }
}
