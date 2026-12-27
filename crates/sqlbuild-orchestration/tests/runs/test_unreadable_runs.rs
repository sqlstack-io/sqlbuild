//! A run row the store can't read is named by a marker in its listing window; the rows beside it still list and page, and a queued one fails on its own instead of stopping admission, as does one pinned to a snapshot another SQLBuild release published.

use crate::runs::models::SqlRunHost;
use std::collections::{BTreeMap, BTreeSet};

use uuid::Uuid;

use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::models::{RunChange, RunChangeRequest, RunClaim};
use crate::runs::tests::claim_helpers::{finish, succeed};
use crate::runs::tests::helpers::{
    json_column, listed, make_unreadable, request, request_runs, rows, run_numbers, snapshot,
    started_daily_group,
};
use crate::runs::tests::test_types::{
    UnaddressableQueuedRunTestCase, UnreadableCancelTestCase, UnreadableGroupMemberTestCase,
    UnreadableQueuedRunTestCase, UnreadableRunTestCase,
};
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::runs::constants::RUN_TERMINATED_EVENT;
use dagnet_server::runs::main::execution::advance_groups::advance_groups;
use dagnet_server::runs::main::execution::change_run::change_run;
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use dagnet_server::runs::models::RunAuthority;
use dagnet_server::runs::models::RunOutcome;
use dagnet_server::runs::models::{NodeOutcome, RunDispatch, RunReasonCode};
use dagnet_server::runs::types::RunsListing;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{Parameter, TransactionMode};

#[test]
fn given_one_unreadable_run_row_among_good_ones_when_listed_then_the_good_runs_list_and_a_marker_names_it()
 {
    let test_cases = [
        UnreadableRunTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_newest: (vec![4, 2, 1], vec![3]),
            expected_window_of_two: (vec![4], vec![3]),
            expected_queue: (vec![1, 2, 4], Vec::new()),
            expected_after_marker: vec![2],
            expected_error: "missing field `kind`",
        },
        UnreadableRunTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_newest: (vec![4, 2, 1], vec![3]),
            expected_window_of_two: (vec![4], vec![3]),
            expected_queue: (vec![1, 2, 4], Vec::new()),
            expected_after_marker: vec![2],
            expected_error: "missing field `kind`",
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
            let requests: Vec<_> = (1..=4)
                .map(|id| request((location, published.snapshot_id), id, 1, &["orders"]))
                .collect();
            request_runs(store, &requests).await;
            let transaction = begin(store, TransactionMode::Write).await.expect("begin");
            let (transaction, _) = query(
                transaction,
                "UPDATE sqb_runs SET request_json='{}', status='success' WHERE run_id=$1",
                vec![Parameter::Id(Uuid::from_u128(3))],
            )
            .await
            .expect("end run 3 with a stored request no release reads");
            commit(transaction).await.expect("commit");

            let newest = listed(store, location, RunsListing::Newest(10, None)).await;
            let marker = newest.unreadable[0].clone();
            let after_marker = listed(
                store,
                location,
                RunsListing::Newest(1, Some((marker.queued_at, marker.run_id))),
            )
            .await;

            assert_eq!(
                (
                    run_numbers(&newest),
                    run_numbers(&listed(store, location, RunsListing::Newest(2, None)).await),
                    run_numbers(&listed(store, location, RunsListing::Queue(10)).await),
                    run_numbers(&after_marker).0,
                    marker.error,
                ),
                (
                    test_case.expected_newest,
                    test_case.expected_window_of_two,
                    test_case.expected_queue,
                    test_case.expected_after_marker,
                    test_case.expected_error.to_owned(),
                ),
                "{}: the readable runs list, the marker takes its place in each window, and paging on from it continues past it",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_an_unreadable_queued_run_ahead_of_good_ones_when_the_scheduler_claims_then_it_fails_alone_and_the_rest_are_admitted()
 {
    let test_cases = [
        UnreadableQueuedRunTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_queue: (vec![2, 3], vec![1]),
            expected_claims: vec![Some(2), Some(3), None, None],
            expected_status: "failed",
            expected_reason: "run_record_unreadable: missing field `run_id`",
            expected_reason_code: Some(RunReasonCode::RunRecordUnreadable),
        },
        UnreadableQueuedRunTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_queue: (vec![2, 3], vec![1]),
            expected_claims: vec![Some(2), Some(3), None, None],
            expected_status: "failed",
            expected_reason: "run_record_unreadable: missing field `run_id`",
            expected_reason_code: Some(RunReasonCode::RunRecordUnreadable),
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
            let scope = (location, published.snapshot_id);
            request_runs(
                store,
                &[
                    request(scope, 1, 3, &["orders"]),
                    request(scope, 2, 2, &["products"]),
                    request(scope, 3, 1, &["customers"]),
                ],
            )
            .await;
            let transaction = begin(store, TransactionMode::Write).await.expect("begin");
            let (transaction, _) = query(
                transaction,
                "UPDATE sqb_runs SET request_json='{}' WHERE run_id=$1",
                vec![Parameter::Id(Uuid::from_u128(1))],
            )
            .await
            .expect("leave run 1 queued with a stored request no release reads");
            commit(transaction).await.expect("commit");
            let queue = run_numbers(&listed(store, location, RunsListing::Queue(10)).await);
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let mut claims: Vec<Option<u128>> = Vec::new();
            for _ in 0..4 {
                claims.push(
                    claim_next_run::<SqlRunHost>(store, &lease, &BTreeMap::new(), None)
                        .await
                        .expect("claim past the unreadable run")
                        .map(|claim| claim.request.run_id.as_u128()),
                );
            }
            let ended = rows(
                store,
                "SELECT status, status_reason FROM sqb_runs WHERE run_id=$1",
                vec![Parameter::Id(Uuid::from_u128(1))],
            )
            .await;
            // The run's record doesn't decode, so its listing marker carries no code; the code is on its terminal event.
            let terminated = rows(
                store,
                "SELECT payload FROM recall_events WHERE event_type=$1 AND invocation_id=$2",
                vec![
                    Parameter::Text(RUN_TERMINATED_EVENT.into()),
                    Parameter::Text(format!("scheduler/{}", Uuid::from_u128(1))),
                ],
            )
            .await;
            let reason_code: Option<RunReasonCode> = serde_json::from_value(
                json_column(&terminated[0]["payload"])["change"]["change"]["reason_code"].clone(),
            )
            .expect("a reason code or none");

            assert_eq!(
                (
                    queue,
                    claims,
                    ended[0]["status"].as_str().unwrap_or_default(),
                    ended[0]["status_reason"].as_str().unwrap_or_default(),
                    reason_code,
                ),
                (
                    test_case.expected_queue,
                    test_case.expected_claims,
                    test_case.expected_status,
                    test_case.expected_reason,
                    test_case.expected_reason_code,
                ),
                "{}: the queue names the unreadable run, the scheduler fails it with its decode error and admits the others",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_queued_run_pinned_to_another_release_s_snapshot_when_the_scheduler_claims_then_it_fails_before_launch_and_the_rest_are_admitted()
 {
    let reason: &str = "this run's snapshot was published by SQLBuild 99.0.0 and the server runs SQLBuild 0.0.0-test; publish it again from a location that runs SQLBuild 0.0.0-test";
    let test_cases = [
        UnreadableQueuedRunTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_queue: (vec![1, 2, 3], vec![]),
            expected_claims: vec![Some(2), Some(3), None],
            expected_status: "failed",
            expected_reason: reason,
            expected_reason_code: Some(RunReasonCode::ReleaseMismatch),
        },
        UnreadableQueuedRunTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_queue: (vec![1, 2, 3], vec![]),
            expected_claims: vec![Some(2), Some(3), None],
            expected_status: "failed",
            expected_reason: reason,
            expected_reason_code: Some(RunReasonCode::ReleaseMismatch),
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
            let older = create_location(store, "older orders", "test-admin")
                .await
                .expect("older location");
            let published = publish_snapshot(store, &snapshot(location))
                .await
                .expect("snapshot");
            let mut other_release = snapshot(older);
            other_release.sqb_version = "99.0.0".into();
            let other_release = publish_snapshot(store, &other_release)
                .await
                .expect("snapshot from another release");
            let scope = (location, published.snapshot_id);
            request_runs(
                store,
                &[
                    request((older, other_release.snapshot_id), 1, 3, &["orders"]),
                    request(scope, 2, 2, &["products"]),
                    request(scope, 3, 1, &["customers"]),
                ],
            )
            .await;
            let queue = (
                run_numbers(&listed(store, location, RunsListing::Queue(10)).await).0,
                run_numbers(&listed(store, older, RunsListing::Queue(10)).await).0,
            );
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let mut claims: Vec<Option<u128>> = Vec::new();
            for _ in 0..3 {
                claims.push(
                    claim_next_run::<SqlRunHost>(store, &lease, &BTreeMap::new(), None)
                        .await
                        .expect("claim past the other release's run")
                        .map(|claim| claim.request.run_id.as_u128()),
                );
            }
            let ended = rows(
                store,
                "SELECT status, status_reason, launched_at FROM sqb_runs WHERE run_id=$1",
                vec![Parameter::Id(Uuid::from_u128(1))],
            )
            .await;
            let terminated = rows(
                store,
                "SELECT payload FROM recall_events WHERE event_type=$1 AND invocation_id=$2",
                vec![
                    Parameter::Text(RUN_TERMINATED_EVENT.into()),
                    Parameter::Text(format!("scheduler/{}", Uuid::from_u128(1))),
                ],
            )
            .await;
            let reason_code: Option<RunReasonCode> = serde_json::from_value(
                json_column(&terminated[0]["payload"])["change"]["change"]["reason_code"].clone(),
            )
            .expect("a reason code or none");

            assert_eq!(
                (
                    ([queue.1, queue.0].concat(), Vec::<u128>::new()),
                    claims,
                    ended[0]["status"].as_str().unwrap_or_default(),
                    ended[0]["status_reason"].as_str().unwrap_or_default(),
                    reason_code,
                    ended[0]["launched_at"].is_null(),
                ),
                (
                    test_case.expected_queue,
                    test_case.expected_claims,
                    test_case.expected_status,
                    test_case.expected_reason,
                    test_case.expected_reason_code,
                    true,
                ),
                "{}: the scheduler fails the run pinned to another release's snapshot before launch and admits the others",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_queued_row_whose_run_id_cannot_be_read_when_the_scheduler_claims_then_it_is_skipped_and_the_rest_are_admitted()
 {
    // PostgreSQL stores run IDs as UUIDs, so only SQLite can hold a run ID that doesn't parse.
    let test_cases = [UnaddressableQueuedRunTestCase {
        description: "SQLite",
        backend: Backend::Sqlite,
        expected_claims: vec![Some(1), Some(2), Some(3), None],
        expected_queued: vec!["not-a-run-id"],
    }];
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
            let scope = (location, published.snapshot_id);
            request_runs(
                store,
                &[
                    request(scope, 1, 3, &["orders"]),
                    request(scope, 2, 2, &["products"]),
                    request(scope, 3, 1, &["customers"]),
                ],
            )
            .await;
            let mut transaction = begin(store, TransactionMode::Write).await.expect("begin");
            for (statement, parameters) in [
                (
                    "CREATE TEMP TABLE copied AS SELECT * FROM sqb_runs WHERE run_id=$1",
                    vec![Parameter::Id(Uuid::from_u128(1))],
                ),
                (
                    "UPDATE copied SET run_id='not-a-run-id', request_json='{}', priority=9",
                    vec![],
                ),
                ("INSERT INTO sqb_runs SELECT * FROM copied", vec![]),
            ] {
                (transaction, _) = query(transaction, statement, parameters)
                    .await
                    .expect("queue a row under a run ID no release reads, first in claim order");
            }
            commit(transaction).await.expect("commit");
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let mut claims: Vec<Option<u128>> = Vec::new();
            for _ in 0..4 {
                claims.push(
                    claim_next_run::<SqlRunHost>(store, &lease, &BTreeMap::new(), None)
                        .await
                        .expect("claim past the unaddressable run")
                        .map(|claim| claim.request.run_id.as_u128()),
                );
            }
            let queued: Vec<String> = rows(
                store,
                "SELECT run_id FROM sqb_runs WHERE status='queued' AND worker_instance IS NULL",
                vec![],
            )
            .await
            .into_iter()
            .map(|row| row["run_id"].as_str().unwrap_or_default().to_owned())
            .collect();

            assert_eq!(
                (claims, queued),
                (
                    test_case.expected_claims,
                    test_case
                        .expected_queued
                        .into_iter()
                        .map(str::to_owned)
                        .collect::<Vec<_>>(),
                ),
                "{}: the scheduler skips the row it can't address, leaves it as it is, and admits the others",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_running_group_with_an_unreadable_member_when_the_scheduler_claims_and_advances_then_it_fails_as_a_member_under_the_groups_rules_and_other_runs_carry_on()
 {
    let test_cases = [
        UnreadableGroupMemberTestCase {
            description: "SQLite, partial by default",
            backend: Backend::Sqlite,
            dependency_failure: serde_json::json!({}),
            expected_claimed: BTreeSet::from(["adhoc", "build_customers", "load_inventory"]),
            expected_skipped_nodes: vec![BTreeMap::from([("customers", "orders")])],
            expected_ended: vec![
                ("build_customers", "success", "synthetic child completed"),
                (
                    "daily",
                    "failed",
                    "load_orders failed: run_record_unreadable: missing field `run_id`",
                ),
                ("load_inventory", "success", "synthetic child completed"),
                (
                    "load_orders",
                    "failed",
                    "run_record_unreadable: missing field `run_id`",
                ),
            ],
        },
        UnreadableGroupMemberTestCase {
            description: "SQLite, skip",
            backend: Backend::Sqlite,
            dependency_failure: serde_json::json!({"build_customers": "skip"}),
            expected_claimed: BTreeSet::from(["adhoc", "load_inventory"]),
            expected_skipped_nodes: Vec::new(),
            expected_ended: vec![
                (
                    "build_customers",
                    "skipped",
                    "skipped because load_orders did not succeed",
                ),
                (
                    "daily",
                    "failed",
                    "load_orders failed: run_record_unreadable: missing field `run_id`; \
                     build_customers was skipped: skipped because load_orders did not succeed",
                ),
                ("load_inventory", "success", "synthetic child completed"),
                (
                    "load_orders",
                    "failed",
                    "run_record_unreadable: missing field `run_id`",
                ),
            ],
        },
        UnreadableGroupMemberTestCase {
            description: "PostgreSQL, partial by default",
            backend: Backend::Postgres,
            dependency_failure: serde_json::json!({}),
            expected_claimed: BTreeSet::from(["adhoc", "build_customers", "load_inventory"]),
            expected_skipped_nodes: vec![BTreeMap::from([("customers", "orders")])],
            expected_ended: vec![
                ("build_customers", "success", "synthetic child completed"),
                (
                    "daily",
                    "failed",
                    "load_orders failed: run_record_unreadable: missing field `run_id`",
                ),
                ("load_inventory", "success", "synthetic child completed"),
                (
                    "load_orders",
                    "failed",
                    "run_record_unreadable: missing field `run_id`",
                ),
            ],
        },
        UnreadableGroupMemberTestCase {
            description: "PostgreSQL, skip",
            backend: Backend::Postgres,
            dependency_failure: serde_json::json!({"build_customers": "skip"}),
            expected_claimed: BTreeSet::from(["adhoc", "load_inventory"]),
            expected_skipped_nodes: Vec::new(),
            expected_ended: vec![
                (
                    "build_customers",
                    "skipped",
                    "skipped because load_orders did not succeed",
                ),
                (
                    "daily",
                    "failed",
                    "load_orders failed: run_record_unreadable: missing field `run_id`; \
                     build_customers was skipped: skipped because load_orders did not succeed",
                ),
                ("load_inventory", "success", "synthetic child completed"),
                (
                    "load_orders",
                    "failed",
                    "run_record_unreadable: missing field `run_id`",
                ),
            ],
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let (location, snapshot_id, lease) =
                started_daily_group(store, test_case.dependency_failure).await;
            let limits = BTreeMap::new();
            let dispatch = RunDispatch::from(Some((location, "development")));
            make_unreadable(store, "load_orders").await;
            request_runs(
                store,
                &[request((location, snapshot_id), 99, 0, &["products"])],
            )
            .await;
            let mut claimed: Vec<RunClaim> = Vec::new();
            for _ in 0..4 {
                claimed.extend(
                    claim_next_run::<SqlRunHost>(store, &lease, &limits, dispatch)
                        .await
                        .expect("claim while the group has an unreadable member"),
                );
            }
            advance_groups::<SqlRunHost>(store, &lease, (&limits, dispatch))
                .await
                .expect("advance the group past its unreadable member");
            let mut skipped_by_dependant: Vec<BTreeMap<String, String>> = Vec::new();
            for claim in claimed
                .iter()
                .filter(|claim| claim.request.job_key.as_deref() == Some("build_customers"))
            {
                let execution = crate::runs::main::execution::run_execution::run_execution(
                    store,
                    (claim.request.run_id, claim.claim_id),
                    dagnet_server::lost_runs::models::StaleClaimTimeout::default(),
                )
                .await
                .expect("execution")
                .expect("claimed");
                skipped_by_dependant
                    .push(crate::runs::tests::helpers::core_skips(store, &execution).await);
            }
            for claim in claimed
                .iter()
                .filter(|claim| claim.request.job_key.is_some())
            {
                succeed(store, claim).await;
            }
            advance_groups::<SqlRunHost>(store, &lease, (&limits, dispatch))
                .await
                .expect("finish the group");
            let ended: Vec<(String, String, String)> = rows(
                store,
                "SELECT job_key AS job, status, COALESCE(status_reason, '') AS reason \
                 FROM sqb_runs WHERE job_key IS NOT NULL ORDER BY job",
                vec![],
            )
            .await
            .into_iter()
            .map(|row| {
                (
                    row["job"].as_str().unwrap_or_default().to_owned(),
                    row["status"].as_str().unwrap_or_default().to_owned(),
                    row["reason"].as_str().unwrap_or_default().to_owned(),
                )
            })
            .collect();

            assert_eq!(
                (
                    claimed
                        .iter()
                        .map(|claim| claim.request.job_key.as_deref().unwrap_or("adhoc"))
                        .collect::<BTreeSet<_>>(),
                    skipped_by_dependant,
                    ended,
                ),
                (
                    test_case.expected_claimed,
                    test_case
                        .expected_skipped_nodes
                        .into_iter()
                        .map(|skipped| {
                            skipped
                                .into_iter()
                                .map(|(node, cause)| (node.to_owned(), cause.to_owned()))
                                .collect::<BTreeMap<_, _>>()
                        })
                        .collect::<Vec<_>>(),
                    test_case
                        .expected_ended
                        .into_iter()
                        .map(|(job, status, reason)| (
                            job.to_owned(),
                            status.to_owned(),
                            reason.to_owned()
                        ))
                        .collect::<Vec<_>>(),
                ),
                "{}: the unreadable member fails on its own, its dependant follows its policy as after any member failure, the independent member and an unrelated run are claimed, and the group ends failed",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_running_member_whose_record_becomes_unreadable_when_it_or_its_group_is_cancelled_then_the_cancel_reaches_it_and_the_group_ends_cancelled()
 {
    let test_cases = [
        UnreadableCancelTestCase {
            description: "SQLite, the member is cancelled",
            backend: Backend::Sqlite,
            cancel_group: false,
            expected_cancel: (true, "cancelled", "cancelled"),
        },
        UnreadableCancelTestCase {
            description: "SQLite, the group is cancelled",
            backend: Backend::Sqlite,
            cancel_group: true,
            expected_cancel: (true, "cancelled", "cancelled"),
        },
        UnreadableCancelTestCase {
            description: "PostgreSQL, the group is cancelled",
            backend: Backend::Postgres,
            cancel_group: true,
            expected_cancel: (true, "cancelled", "cancelled"),
        },
        UnreadableCancelTestCase {
            description: "PostgreSQL, the member is cancelled",
            backend: Backend::Postgres,
            cancel_group: false,
            expected_cancel: (true, "cancelled", "cancelled"),
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let (location, _, lease) = started_daily_group(store, serde_json::json!({})).await;
            let limits = BTreeMap::new();
            let dispatch = RunDispatch::from(Some((location, "development")));
            let mut claimed: Vec<RunClaim> = Vec::new();
            for _ in 0..2 {
                claimed.extend(
                    claim_next_run::<SqlRunHost>(store, &lease, &limits, dispatch)
                        .await
                        .expect("claim the independent members"),
                );
            }
            let orders = claimed
                .iter()
                .find(|claim| claim.request.job_key.as_deref() == Some("load_orders"))
                .expect("load_orders claimed")
                .clone();
            let cancelled = [
                (orders.request.run_id, !test_case.cancel_group),
                (
                    orders.request.parent_run_id.expect("group"),
                    test_case.cancel_group,
                ),
            ]
            .into_iter()
            .filter_map(|(run_id, chosen)| chosen.then_some(run_id));
            make_unreadable(store, "load_orders").await;
            let operator = AuditContext {
                actor: "test-operator".into(),
                granting_role: "operator".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            for run_id in cancelled {
                change_run::<SqlRunHost>(
                    store,
                    RunAuthority::Operator(&operator),
                    &RunChangeRequest {
                        event_id: Uuid::now_v7(),
                        run_id,
                        claim_id: None,
                        change: RunChange::CancelRequested {
                            actor: "test-operator".into(),
                            reason: "Stop the orders load".into(),
                        },
                    },
                )
                .await
                .expect("request the cancel");
            }
            advance_groups::<SqlRunHost>(store, &lease, (&limits, dispatch))
                .await
                .expect("pass the group's cancel to its members");
            let requested = !rows(
                store,
                "SELECT 1 AS requested FROM sqb_runs WHERE run_id=$1 AND cancel_requested_at IS NOT NULL",
                vec![Parameter::Id(orders.request.run_id)],
            )
            .await
            .is_empty();
            let outcomes = BTreeMap::from([(
                orders.request.run_id,
                (NodeOutcome::Cancelled, RunOutcome::Cancelled),
            )]);
            for claim in &claimed {
                finish(
                    store,
                    claim,
                    outcomes
                        .get(&claim.request.run_id)
                        .copied()
                        .unwrap_or((NodeOutcome::Success, RunOutcome::Success)),
                )
                .await;
            }
            advance_groups::<SqlRunHost>(store, &lease, (&limits, dispatch))
                .await
                .expect("advance the group past load_orders");
            let rest = claim_next_run::<SqlRunHost>(store, &lease, &limits, dispatch)
                .await
                .expect("claim what the group still runs");
            for claim in rest.iter() {
                succeed(store, claim).await;
            }
            advance_groups::<SqlRunHost>(store, &lease, (&limits, dispatch))
                .await
                .expect("finish the group");
            let status = |job: &'static str| {
                rows(
                    store,
                    "SELECT status FROM sqb_runs WHERE job_key=$1 ORDER BY queued_at DESC LIMIT 1",
                    vec![Parameter::Text(job.into())],
                )
            };
            let (orders_status, group_status) =
                (status("load_orders").await, status("daily").await);

            assert_eq!(
                (
                    requested,
                    orders_status[0]["status"].as_str().unwrap_or_default(),
                    group_status[0]["status"].as_str().unwrap_or_default(),
                ),
                test_case.expected_cancel,
                "{}: the cancel reaches the member whose record can't be read, and the group ends cancelled, not failed",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
