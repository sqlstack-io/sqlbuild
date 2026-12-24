//! A person's cancel of one member job inside its group run, while the member is still queued or running.

use crate::runs::models::SqlRunHost;
use std::collections::BTreeMap;

use uuid::Uuid;

use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::main::execution::run_execution::run_execution;
use crate::runs::main::requests::request_member_cancel::request_member_cancel;
use crate::runs::main::requests::request_member_retry::request_member_retry;
use crate::runs::models::RunChange;
use crate::runs::tests::claim_helpers::{finish, wait_out_retry_delay};
use crate::runs::tests::helpers::rows;
use crate::runs::tests::retry_helpers::{
    claim_ready, member, member_cancel, member_retry, refusal, report, run_record, skipped_because,
    start_group_case, start_member_retry_group, view_only,
};
use crate::runs::tests::test_types::{
    CancelledUpstreamTestCase, FailedMemberCancelTestCase, MemberCancelRequestTestCase,
    RecoveredMemberCancelTestCase,
};
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_server::group_outcomes::models::JobGroupRootFailure;
use dagnet_server::groups::models::RunStatus;
use dagnet_server::lost_runs::models::StaleClaimTimeout;
use dagnet_server::runs::main::execution::advance_groups::advance_groups;
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use dagnet_server::runs::main::groups::root_failures::root_failures;
use dagnet_server::runs::models::NodeOutcome;
use dagnet_server::runs::models::RetryMemberScope;
use dagnet_server::runs::models::RunOutcome;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{Parameter, TransactionMode};

#[test]
fn given_a_running_group_when_a_person_cancels_a_queued_member_then_it_ends_cancelled_naming_them_and_the_group_ends_cancelled()
 {
    let expected_cancelled = (
        RunStatus::Cancelled,
        "cancelled before launch",
        "orders-admin",
        "The orders feed is wrong",
    );
    let expected_refusals = [
        "control-plane operation denied: missing run.cancel permission for this target; granted by roles: operator, developer, admin",
        "invalid control-plane data: member cancel needs a reason",
        "invalid control-plane data: inventory_job is not a member of this job group run",
    ];
    let expected_ended_refusal = "invalid control-plane data: marts_job already ended cancelled; only a queued or running member can be cancelled";
    let expected_group = (
        RunStatus::Cancelled,
        "marts_job cancelled by orders-admin: The orders feed is wrong",
    );
    let test_cases = [
        MemberCancelRequestTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_refusals,
            expected_cancelled,
            expected_ended_refusal,
            expected_group,
        },
        MemberCancelRequestTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_refusals,
            expected_cancelled,
            expected_ended_refusal,
            expected_group,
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
                start_group_case(store, ("member_cancel_request.json", false, view_only())).await;
            let (limits, lease) = (BTreeMap::new(), &started.lease);
            let scope = (started.location_id, "development");
            let admin = (&started.context, started.people.0);
            let support = (&started.context, started.people.1);
            let mut refusals = Vec::new();
            for (job, reason, credentials) in [
                ("marts_job", "The orders feed is wrong", support),
                ("marts_job", " ", admin),
                ("inventory_job", "The orders feed is wrong", admin),
            ] {
                let request = member_cancel(&started, (job, reason));
                refusals.push(refusal(
                    request_member_cancel(store, credentials, &request).await,
                ));
            }
            assert_eq!(
                refusals, test_case.expected_refusals,
                "{}",
                test_case.description
            );

            let request = member_cancel(&started, ("marts_job", "The orders feed is wrong"));
            let applied = request_member_cancel(store, admin, &request)
                .await
                .expect("cancel");
            let replayed = request_member_cancel(store, admin, &request)
                .await
                .expect("replay");
            assert_eq!(
                (applied, replayed),
                (true, false),
                "{}: the same request cancels once",
                test_case.description
            );
            let marts = member(store, &started, "marts_job").await;
            assert_eq!(
                (
                    marts.status,
                    marts.status_reason.as_deref().unwrap_or_default(),
                    marts.canceller_name.as_deref().unwrap_or_default(),
                    marts.cancel_reason.as_deref().unwrap_or_default(),
                ),
                test_case.expected_cancelled,
                "{}",
                test_case.description
            );
            assert_eq!(
                marts.cancelled_by,
                Some(format!("principal:{}", started.people.0)),
                "{}: the record keeps the stored actor",
                test_case.description
            );
            let again = member_cancel(&started, ("marts_job", "The orders feed is wrong"));
            assert_eq!(
                refusal(request_member_cancel(store, admin, &again).await),
                test_case.expected_ended_refusal,
                "{}",
                test_case.description
            );
            let staging = member(store, &started, "staging_job").await;
            assert_eq!(
                (staging.status.is_terminal(), staging.cancel_requested_at),
                (false, None),
                "{}: the member it doesn't stop carries on",
                test_case.description
            );

            finish(
                store,
                &started.staging,
                (NodeOutcome::Success, RunOutcome::Success),
            )
            .await;
            for _ in 0..2 {
                advance_groups::<SqlRunHost>(store, lease, (&limits, scope))
                    .await
                    .expect("finish group");
            }
            let group = run_record(store, &started, started.group).await;
            assert_eq!(
                (
                    group.status,
                    group.status_reason.as_deref().unwrap_or_default()
                ),
                test_case.expected_group,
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
fn given_a_failed_member_whose_retry_a_person_cancels_when_the_group_ends_then_it_ends_failed_and_a_replayed_cancel_changes_nothing()
 {
    let test_cases = [
        FailedMemberCancelTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_group: RunStatus::Failed,
            expected_replay: Ok(false),
            expected_root_failures: ["customers", "inventory", "products"]
                .map(|node| JobGroupRootFailure {
                    job_key: "staging_job".into(),
                    node_key: Some(node.into()),
                    blocked_jobs: Vec::new(),
                    blocked_nodes: Vec::new(),
                    blocked_node_count: 0,
                })
                .to_vec(),
        },
        FailedMemberCancelTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_group: RunStatus::Failed,
            expected_replay: Ok(false),
            expected_root_failures: ["customers", "inventory", "products"]
                .map(|node| JobGroupRootFailure {
                    job_key: "staging_job".into(),
                    node_key: Some(node.into()),
                    blocked_jobs: Vec::new(),
                    blocked_nodes: Vec::new(),
                    blocked_node_count: 0,
                })
                .to_vec(),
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
            advance_groups::<SqlRunHost>(store, lease, (&limits, scope))
                .await
                .expect("queue the automatic retry");
            let cancel = member_cancel(&started, ("staging_job", "The orders feed is wrong"));
            assert!(
                request_member_cancel(store, admin, &cancel)
                    .await
                    .expect("cancel the retry"),
                "{}: the waiting retry is cancelled",
                test_case.description
            );
            let retry = member_retry(&started, ("staging_job", RetryMemberScope::WholeJob));
            assert!(
                request_member_retry(store, admin, &retry)
                    .await
                    .expect("retry"),
                "{}: a person retries the cancelled member",
                test_case.description
            );
            let replayed = request_member_cancel(store, admin, &cancel)
                .await
                .map_err(|_| "refused");
            assert_eq!(
                replayed, test_case.expected_replay,
                "{}: the replay finds the attempt it cancelled",
                test_case.description
            );
            let cancel_retry =
                member_cancel(&started, ("staging_job", "The orders feed is still wrong"));
            assert!(
                request_member_cancel(store, admin, &cancel_retry)
                    .await
                    .expect("cancel the person's retry"),
                "{}: the person's retry is cancelled too",
                test_case.description
            );
            for _ in 0..2 {
                advance_groups::<SqlRunHost>(store, lease, (&limits, scope))
                    .await
                    .expect("advance");
            }
            for claim in claim_ready(store, &started).await.values() {
                finish(store, claim, (NodeOutcome::Success, RunOutcome::Success)).await;
            }
            for _ in 0..2 {
                advance_groups::<SqlRunHost>(store, lease, (&limits, scope))
                    .await
                    .expect("finish group");
            }
            assert_eq!(
                run_record(store, &started, started.group).await.status,
                test_case.expected_group,
                "{}: staging's failure fails the group though its retries were cancelled",
                test_case.description
            );
            let transaction = begin(store, TransactionMode::Read).await.expect("begin");
            let (transaction, roots) =
                root_failures::<crate::runs::models::SqlRunHost>(transaction, started.group)
                    .await
                    .expect("root failures");
            commit(transaction).await.expect("commit");
            assert_eq!(
                roots, test_case.expected_root_failures,
                "{}: staging's failed attempt is the root, not its cancelled retries",
                test_case.description
            );
            completed += 1;
            close_test_store(fixture).await;
        });
    }
    assert_eq!(completed, 2, "both backends run");
}

#[test]
fn given_a_member_whose_retry_recovered_when_a_person_cancels_its_next_attempt_then_the_group_ends_cancelled()
 {
    let test_cases = [
        RecoveredMemberCancelTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_group: RunStatus::Cancelled,
        },
        RecoveredMemberCancelTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_group: RunStatus::Cancelled,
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
            advance_groups::<SqlRunHost>(store, lease, (&limits, scope))
                .await
                .expect("queue the automatic retry");
            let automatic = Uuid::new_v5(&started.staging.request.run_id, b"retry");
            wait_out_retry_delay(
                store,
                (lease, (&limits, scope)),
                (automatic, 900),
                test_case.description,
            )
            .await;
            let retry = claim_next_run::<SqlRunHost>(store, lease, &limits, Some(scope))
                .await
                .expect("claim the retry")
                .expect("retry ready");
            finish(store, &retry, (NodeOutcome::Success, RunOutcome::Success)).await;
            let again = member_retry(&started, ("staging_job", RetryMemberScope::WholeJob));
            assert!(
                request_member_retry(store, admin, &again)
                    .await
                    .expect("retry the recovered member"),
                "{}: a person runs staging again",
                test_case.description
            );
            let cancel = member_cancel(&started, ("staging_job", "Not needed after all"));
            assert!(
                request_member_cancel(store, admin, &cancel)
                    .await
                    .expect("cancel the person's attempt"),
                "{}: the person's attempt is cancelled",
                test_case.description
            );
            for _ in 0..2 {
                advance_groups::<SqlRunHost>(store, lease, (&limits, scope))
                    .await
                    .expect("advance");
            }
            for claim in claim_ready(store, &started).await.values() {
                finish(store, claim, (NodeOutcome::Success, RunOutcome::Success)).await;
            }
            for _ in 0..2 {
                advance_groups::<SqlRunHost>(store, lease, (&limits, scope))
                    .await
                    .expect("finish group");
            }
            assert_eq!(
                run_record(store, &started, started.group).await.status,
                test_case.expected_group,
                "{}: the failure its retry recovered doesn't fail the group",
                test_case.description
            );
            completed += 1;
            close_test_store(fixture).await;
        });
    }
    assert_eq!(completed, 2, "both backends run");
}

#[test]
fn given_a_running_member_a_person_cancels_when_its_dependents_react_then_each_policy_follows_the_cancel()
 {
    let expected_skipped = (
        RunStatus::Skipped,
        false,
        "skipped because staging_job was cancelled by orders-admin: The customer extract is wrong",
        vec!["customers"],
    );
    let expected_launched = BTreeMap::from([
        ("marts_job", vec![("orders", "customers")]),
        ("products_job", vec![("products", "customers")]),
    ]);
    let expected_group = (
        RunStatus::Cancelled,
        "staging_job cancelled by orders-admin: The customer extract is wrong; \
         inventory_job was skipped: skipped because staging_job was cancelled by orders-admin: The customer extract is wrong; \
         marts_job was blocked: worker finished; \
         products_job was blocked: worker finished",
    );
    let test_cases = [
        CancelledUpstreamTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_skipped: expected_skipped.clone(),
            expected_launched: expected_launched.clone(),
            expected_launched_status: RunStatus::Blocked,
            expected_group,
        },
        CancelledUpstreamTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_skipped,
            expected_launched,
            expected_launched_status: RunStatus::Blocked,
            expected_group,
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
                start_group_case(store, ("member_cancel_dependents.json", false, view_only()))
                    .await;
            let (limits, lease) = (BTreeMap::new(), &started.lease);
            let scope = (started.location_id, "development");
            let admin = (&started.context, started.people.0);
            let cancel = member_cancel(&started, ("staging_job", "The customer extract is wrong"));
            assert!(
                request_member_cancel(store, admin, &cancel)
                    .await
                    .expect("cancel staging"),
                "{}: a person cancels the running staging member",
                test_case.description
            );
            finish(
                store,
                &started.staging,
                (NodeOutcome::Cancelled, RunOutcome::Cancelled),
            )
            .await;
            advance_groups::<SqlRunHost>(store, lease, (&limits, scope))
                .await
                .expect("react to the cancel");

            let mut launched = BTreeMap::new();
            for (job, claim) in claim_ready(store, &started).await {
                let execution = run_execution(
                    store,
                    (claim.request.run_id, claim.claim_id),
                    StaleClaimTimeout::default(),
                )
                .await
                .expect("execution")
                .expect("claimed");
                let skipped = crate::runs::tests::helpers::core_skips(store, &execution).await;
                report(store, &claim, RunChange::Started).await;
                for (node, cause) in &skipped {
                    report(store, &claim, skipped_because(node, cause)).await;
                }
                report(
                    store,
                    &claim,
                    RunChange::Finished {
                        outcome: RunOutcome::Failed,
                        reason: "worker finished".into(),
                        reason_code: None,
                        exit_code: Some(0),
                        help: None,
                    },
                )
                .await;
                launched.insert(job, skipped.into_iter().collect::<Vec<_>>());
            }
            assert_eq!(
                launched
                    .iter()
                    .map(|(job, skipped)| (
                        job.as_str(),
                        skipped
                            .iter()
                            .map(|(node, cause)| (node.as_str(), cause.as_str()))
                            .collect::<Vec<_>>()
                    ))
                    .collect::<BTreeMap<_, _>>(),
                test_case.expected_launched,
                "{}: partial and run launch and skip only what reads the cancelled member",
                test_case.description
            );
            for _ in 0..2 {
                advance_groups::<SqlRunHost>(store, lease, (&limits, scope))
                    .await
                    .expect("finish group");
            }

            let inventory = member(store, &started, "inventory_job").await;
            let inventory_causes: Vec<String> = rows(
                store,
                "SELECT skipped_because_of FROM sqb_run_nodes WHERE run_id=$1 AND kind='node'",
                vec![Parameter::Id(inventory.run_id)],
            )
            .await
            .iter()
            .map(|node| node["skipped_because_of"].as_str().unwrap_or("").to_owned())
            .collect();
            assert_eq!(
                (
                    inventory.status,
                    inventory.launched_at.is_some(),
                    inventory.status_reason.as_deref().unwrap_or_default(),
                    inventory_causes
                        .iter()
                        .map(String::as_str)
                        .collect::<Vec<_>>(),
                ),
                (
                    test_case.expected_skipped.0,
                    test_case.expected_skipped.1,
                    test_case.expected_skipped.2,
                    test_case.expected_skipped.3.clone(),
                ),
                "{}: skip ends the member without launching it, naming who cancelled staging",
                test_case.description
            );
            assert_eq!(
                (
                    member(store, &started, "marts_job").await.status,
                    member(store, &started, "products_job").await.status,
                ),
                (
                    test_case.expected_launched_status,
                    test_case.expected_launched_status
                ),
                "{}: a member that skipped only what the cancel held back is blocked",
                test_case.description
            );
            let group = run_record(store, &started, started.group).await;
            assert_eq!(
                (
                    group.status,
                    group.status_reason.as_deref().unwrap_or_default()
                ),
                test_case.expected_group,
                "{}: the group ends cancelled, naming the cancel",
                test_case.description
            );
            completed += 1;
            close_test_store(fixture).await;
        });
    }
    assert_eq!(completed, 2, "both backends run");
}
