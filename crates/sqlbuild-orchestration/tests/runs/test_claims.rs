use crate::runs::models::SqlRunHost;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::num::NonZeroU32;

use crate::runs::main::listings::list_runs::list_runs;
use crate::runs::models::RunClaim;
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use crate::store_recall::tests::helpers::read_recall_events;
use dagnet_server::groups::models::RunStatus;
use dagnet_server::runs::main::claims::list_run_claims::list_run_claims;
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use uuid::Uuid;

use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::lease_helpers::extend_lease_through_test;
use crate::control_store::tests::replica_helpers::second_store;
use crate::control_store::tests::store_helpers::{
    close_store, close_test_store, open_test_store, run,
};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::tests::claim_helpers::{
    claim_after_failing_upstream, holders, publish_on_file, succeed, waiters, waiting_member_claim,
};
use crate::runs::tests::helpers::{job_concurrency_slots, queue, request, snapshot};
use crate::runs::tests::terminal_helpers::finish;
use crate::runs::tests::test_types::{
    BacklogClaimTestCase, DatabaseFileClaimTestCase, FailedUpstreamClaimTestCase,
    GroupLimitTestCase, PriorityClaimsTestCase, QueueStateTestCase, ScopedClaimTestCase,
    WaitingMembersClaimTestCase,
};
use dagnet_server::groups::models::QueueWait;
use dagnet_server::runs::main::lifecycle::list_runs_in::list_runs_in;
use dagnet_server::runs::models::RunQueueState;
use dagnet_server::runs::types::RunsListing;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::TransactionMode;
use dagnet_store::store::testing::STATEMENTS;

#[test]
fn given_higher_priority_work_for_other_scopes_when_a_local_launcher_claims_then_only_its_location_and_target_are_reserved()
 {
    let test_cases = [
        ScopedClaimTestCase {
            description: "SQLite local dispatch cannot reserve another location or target",
            backend: Backend::Sqlite,
            expected_selected_run: 1,
            expected_unscoped_run: 3,
        },
        ScopedClaimTestCase {
            description: "PostgreSQL local dispatch cannot reserve another location or target",
            backend: Backend::Postgres,
            expected_selected_run: 1,
            expected_unscoped_run: 3,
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
            let other = create_location(store, "inventory", "test-admin")
                .await
                .expect("other location");
            let published = publish_snapshot(store, &snapshot(location))
                .await
                .expect("snapshot");
            let other_published = publish_snapshot(store, &snapshot(other))
                .await
                .expect("other location snapshot");
            let mut secondary = snapshot(location);
            secondary.target = "secondary".into();
            let secondary = publish_snapshot(store, &secondary)
                .await
                .expect("other target snapshot");
            let wanted = request((location, published.snapshot_id), 1, 0, &["orders"]);
            let mut other_target = request((location, secondary.snapshot_id), 2, 10, &["orders"]);
            other_target.target = "secondary".into();
            let other_location = request((other, other_published.snapshot_id), 3, 20, &["orders"]);
            for input in [&wanted, &other_target, &other_location] {
                queue(store, input).await;
            }
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let claim = claim_next_run::<SqlRunHost>(
                store,
                &lease,
                &BTreeMap::new(),
                Some((location, "development")),
            )
            .await
            .expect("scoped claim")
            .expect("matching work");
            assert_eq!(claim.job_group_key, None, "{}", test_case.description);
            assert_eq!(
                claim.request.run_id,
                Uuid::from_u128(test_case.expected_selected_run),
                "{}",
                test_case.description
            );
            assert_eq!(
                list_run_claims::<RunClaim>(store, (location, "development"), None)
                    .await
                    .expect("recover queued claim"),
                vec![claim.clone()],
                "recovery includes a committed claim before launch"
            );
            assert!(
                list_run_claims::<RunClaim>(
                    store,
                    (location, "development"),
                    Some(claim.request.run_id)
                )
                .await
                .expect("page after claimed run")
                .is_empty()
            );
            assert!(
                list_run_claims::<RunClaim>(store, (other, "development"), None)
                    .await
                    .expect("unclaimed neighboring location")
                    .is_empty()
            );
            assert!(
                list_run_claims::<RunClaim>(store, (location, "secondary"), None)
                    .await
                    .expect("unclaimed neighboring target")
                    .is_empty()
            );
            assert!(
                claim_next_run::<SqlRunHost>(
                    store,
                    &lease,
                    &BTreeMap::new(),
                    Some((location, "development"))
                )
                .await
                .expect("scope exhausted")
                .is_none()
            );
            finish(store, &lease, &claim).await;
            assert!(
                list_run_claims::<RunClaim>(store, (location, "development"), None)
                    .await
                    .expect("terminal claims are not recoverable")
                    .is_empty()
            );
            let next = claim_next_run::<SqlRunHost>(store, &lease, &BTreeMap::new(), None)
                .await
                .expect("unrestricted claim")
                .expect("other work was not reserved");
            assert_eq!(
                next.request.run_id,
                Uuid::from_u128(test_case.expected_unscoped_run),
                "{}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_overlapping_priority_queues_when_two_launchers_claim_then_free_nodes_are_taken_and_released_nodes_pass_in_claim_order()
 {
    let test_cases = [
        PriorityClaimsTestCase {
            description: "SQLite claims take free nodes and hand released ones to the earliest waiter",
            backend: Backend::Sqlite,
            expected_initial_claims: [2, 3],
            expected_claim_events: 5,
            expected_terminal_events: 3,
        },
        PriorityClaimsTestCase {
            description: "PostgreSQL claims take free nodes and hand released ones to the earliest waiter",
            backend: Backend::Postgres,
            expected_initial_claims: [2, 3],
            expected_claim_events: 5,
            expected_terminal_events: 3,
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate run store");
            let location = create_location(store, "orders", "test-admin")
                .await
                .expect("create location");
            let published = publish_snapshot(store, &snapshot(location))
                .await
                .expect("publish snapshot");
            let scope = (location, published.snapshot_id);
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            for input in [
                request(scope, 1, 1, &["orders"]),
                request(scope, 2, 3, &["orders"]),
                request(scope, 3, 2, &["products"]),
            ] {
                queue(store, &input).await;
            }
            let second = second_store(store).await;
            let limits = BTreeMap::new();
            let (first, other) = tokio::join!(
                claim_next_run::<SqlRunHost>(store, &lease, &limits, None),
                claim_next_run::<SqlRunHost>(&second, &lease, &limits, None)
            );
            let first = first.expect("first claimant").expect("claim available");
            let other = other
                .expect("second claimant")
                .expect("independent claim available");
            let claimed: std::collections::BTreeSet<_> =
                [first.request.run_id, other.request.run_id]
                    .into_iter()
                    .collect();
            assert_eq!(
                claimed,
                test_case
                    .expected_initial_claims
                    .into_iter()
                    .map(Uuid::from_u128)
                    .collect(),
                "{}",
                test_case.description
            );
            let waiting = claim_next_run::<SqlRunHost>(store, &lease, &limits, None)
                .await
                .expect("claim a run writing a held node")
                .expect("a run writing a held node is admitted and waits");
            assert_eq!(waiting.request.run_id, Uuid::from_u128(1));
            queue(store, &request(scope, 4, 9, &["customers", "orders"])).await;
            queue(store, &request(scope, 5, 0, &["customers"])).await;
            let overlapping = claim_next_run::<SqlRunHost>(store, &lease, &limits, None)
                .await
                .expect("claim partly held work")
                .expect("partly held work is admitted");
            assert_eq!(overlapping.request.run_id, Uuid::from_u128(4));
            let later = claim_next_run::<SqlRunHost>(store, &lease, &limits, None)
                .await
                .expect("claim work behind a fresh holder")
                .expect("work behind a fresh holder is admitted");
            assert_eq!(later.request.run_id, Uuid::from_u128(5));
            assert_eq!(
                holders(store).await,
                BTreeMap::from([
                    ("customers".to_owned(), 4),
                    ("orders".to_owned(), 2),
                    ("products".to_owned(), 3)
                ]),
                "{}: each run takes the free nodes it writes",
                test_case.description
            );
            assert_eq!(
                waiters(store).await,
                BTreeMap::from([
                    ("customers".to_owned(), vec![5]),
                    ("orders".to_owned(), vec![1, 4])
                ]),
                "{}: runs wait for held nodes in claim order, not priority",
                test_case.description
            );
            let orders = [&first, &other]
                .into_iter()
                .find(|claim| claim.request.run_id == Uuid::from_u128(2))
                .expect("orders owner");
            finish(store, &lease, orders).await;
            assert_eq!(
                holders(store).await["orders"],
                1,
                "{}: a released node passes to its earliest waiter",
                test_case.description
            );
            finish(store, &lease, &waiting).await;
            finish(store, &lease, &overlapping).await;
            assert_eq!(
                holders(store).await,
                BTreeMap::from([("customers".to_owned(), 5), ("products".to_owned(), 3)]),
                "{}",
                test_case.description
            );
            assert!(waiters(store).await.is_empty());
            let events = read_recall_events(store, 0, 100)
                .await
                .expect("read immutable run stream");
            assert_eq!(
                events
                    .iter()
                    .filter(|event| event["event_type"] == "run_claimed")
                    .count(),
                test_case.expected_claim_events,
                "{}",
                test_case.description
            );
            assert_eq!(
                events
                    .iter()
                    .filter(|event| event["event_type"] == "run_terminated")
                    .count(),
                test_case.expected_terminal_events,
                "{}",
                test_case.description
            );
            let runs = list_runs(store, (location, "development"), 100)
                .await
                .expect("read atomic projections")
                .runs;
            assert_eq!(
                runs.iter()
                    .filter(|run| run.status == RunStatus::Failed)
                    .count(),
                test_case.expected_terminal_events
            );
            close_store(second).await;
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_named_group_limits_when_capacity_is_lowered_then_active_high_slots_still_count_and_terminal_cleanup_unblocks_work()
 {
    let test_cases = [
        GroupLimitTestCase {
            description: "SQLite occupied high slots still count after lowering a group limit",
            backend: Backend::Sqlite,
            expected_unblocked_run: 3,
        },
        GroupLimitTestCase {
            description: "PostgreSQL occupied high slots still count after lowering a group limit",
            backend: Backend::Postgres,
            expected_unblocked_run: 3,
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate run store");
            let location = create_location(store, "orders", "test-admin")
                .await
                .expect("create location");
            let published = publish_snapshot(store, &snapshot(location))
                .await
                .expect("publish snapshot");
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let mut limits = BTreeMap::from([(
                "warehouse".into(),
                NonZeroU32::new(2).expect("nonzero limit"),
            )]);
            for id in 1..=3 {
                let mut input = request((location, published.snapshot_id), id, 0, &["orders"]);
                input.write_set.clear();
                input
                    .job_concurrency_limits
                    .insert("warehouse".into(), job_concurrency_slots(1, 100));
                queue(store, &input).await;
            }
            let first = claim_next_run::<SqlRunHost>(store, &lease, &limits, None)
                .await
                .expect("first slot")
                .expect("available");
            let second = claim_next_run::<SqlRunHost>(store, &lease, &limits, None)
                .await
                .expect("second slot")
                .expect("available");
            assert_eq!(first.request.run_id, Uuid::from_u128(1));
            assert_eq!(second.request.run_id, Uuid::from_u128(2));
            assert!(
                claim_next_run::<SqlRunHost>(store, &lease, &limits, None)
                    .await
                    .expect("group full")
                    .is_none()
            );
            finish(store, &lease, &first).await;
            limits.insert(
                "warehouse".into(),
                NonZeroU32::new(1).expect("nonzero lowered limit"),
            );
            assert!(
                claim_next_run::<SqlRunHost>(store, &lease, &limits, None)
                    .await
                    .expect("high slot counts after limit reduction")
                    .is_none()
            );
            finish(store, &lease, &second).await;
            let third = claim_next_run::<SqlRunHost>(store, &lease, &limits, None)
                .await
                .expect("released group")
                .expect("third queued run");
            assert_eq!(
                third.request.run_id,
                Uuid::from_u128(test_case.expected_unblocked_run),
                "{}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_more_than_one_page_of_runs_writing_a_held_node_when_claiming_then_each_waits_in_claim_order_without_more_work_per_claim()
 {
    let test_cases = [
        BacklogClaimTestCase {
            description: "SQLite admits more than a page of waiters in claim order",
            backend: Backend::Sqlite,
            expected_independent_run: 105,
        },
        BacklogClaimTestCase {
            description: "PostgreSQL admits more than a page of waiters in claim order",
            backend: Backend::Postgres,
            expected_independent_run: 105,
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
            let elected = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let lease = extend_lease_through_test(store, elected).await;
            let limits = BTreeMap::new();
            queue(store, &request(scope, 1, 0, &["orders"])).await;
            claim_next_run::<SqlRunHost>(store, &lease, &limits, None)
                .await
                .expect("claim blocker")
                .expect("available");
            for id in 2..=104 {
                queue(store, &request(scope, id, 0, &["orders"])).await;
            }
            queue(store, &request(scope, 105, -1, &["customers"])).await;
            let mut statements = Vec::new();
            for id in 2..=105 {
                let (claimed, issued) = STATEMENTS
                    .scope(Cell::new(0), async {
                        let claimed =
                            claim_next_run::<SqlRunHost>(store, &lease, &limits, None).await;
                        (claimed, STATEMENTS.with(Cell::get))
                    })
                    .await;
                let claimed = claimed
                    .expect("claim")
                    .expect("every queued run is admitted");
                assert_eq!(
                    claimed.request.run_id,
                    Uuid::from_u128(id),
                    "{}",
                    test_case.description
                );
                statements.push(issued);
            }
            assert_eq!(
                waiters(store).await,
                BTreeMap::from([("orders".to_owned(), (2..=104).collect::<Vec<u128>>())]),
                "{}",
                test_case.description
            );
            assert_eq!(
                holders(store).await,
                BTreeMap::from([
                    ("customers".to_owned(), test_case.expected_independent_run),
                    ("orders".to_owned(), 1)
                ]),
                "{}",
                test_case.description
            );
            assert!(
                statements.iter().all(|issued| *issued <= statements[0]),
                "{}: a claim issues no more statements as waiters pile up: {statements:?}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_blocked_multi_limit_waiter_when_younger_work_arrives_then_shared_limits_drain_without_blocking_unrelated_work()
 {
    let test_cases = [
        GroupLimitTestCase {
            description: "SQLite protects priority across atomic limit sets",
            backend: Backend::Sqlite,
            expected_unblocked_run: 4,
        },
        GroupLimitTestCase {
            description: "PostgreSQL protects priority across atomic limit sets",
            backend: Backend::Postgres,
            expected_unblocked_run: 4,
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
            for (id, priority, nodes, groups) in [
                (1, 100, &["inventory"][..], &["inventory_limit"][..]),
                (
                    2,
                    10,
                    &["orders"][..],
                    &["orders_limit", "inventory_limit"][..],
                ),
                (3, 1, &["customers"][..], &["orders_limit"][..]),
                (4, 0, &["products"][..], &[][..]),
            ] {
                let mut input = request(scope, id, priority, nodes);
                input.job_concurrency_limits = groups
                    .iter()
                    .map(|key| ((*key).into(), job_concurrency_slots(1, 100)))
                    .collect();
                queue(store, &input).await;
            }
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let limits = BTreeMap::from([
                ("orders_limit".into(), NonZeroU32::new(1).expect("one")),
                ("inventory_limit".into(), NonZeroU32::new(1).expect("one")),
            ]);
            let blocker = claim_next_run::<SqlRunHost>(store, &lease, &limits, None)
                .await
                .expect("claim")
                .expect("highest priority");
            assert_eq!(blocker.request.run_id, Uuid::from_u128(1));
            let unrelated = claim_next_run::<SqlRunHost>(store, &lease, &limits, None)
                .await
                .expect("claim")
                .expect("unrelated");
            assert_eq!(
                unrelated.request.run_id,
                Uuid::from_u128(test_case.expected_unblocked_run),
                "{}",
                test_case.description
            );
            assert!(
                claim_next_run::<SqlRunHost>(store, &lease, &limits, None)
                    .await
                    .expect("wait")
                    .is_none()
            );
            succeed(store, &blocker).await;
            let protected = claim_next_run::<SqlRunHost>(store, &lease, &limits, None)
                .await
                .expect("claim")
                .expect("older waiter");
            assert_eq!(protected.request.run_id, Uuid::from_u128(2));
            succeed(store, &protected).await;
            let younger = claim_next_run::<SqlRunHost>(store, &lease, &limits, None)
                .await
                .expect("claim")
                .expect("younger retry");
            assert_eq!(younger.request.run_id, Uuid::from_u128(3));
            succeed(store, &younger).await;
            succeed(store, &unrelated).await;
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_claimed_work_here_and_elsewhere_when_listing_the_queue_then_each_run_shows_its_place_and_what_holds_it_back_without_naming_other_scopes()
 {
    let test_cases = [
        QueueStateTestCase {
            description: "SQLite queue read mirrors admission",
            backend: Backend::Sqlite,
            expected_claim_order: [4, 3, 5],
        },
        QueueStateTestCase {
            description: "PostgreSQL queue read mirrors admission",
            backend: Backend::Postgres,
            expected_claim_order: [4, 3, 5],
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
            let other = create_location(store, "returns", "test-admin")
                .await
                .expect("other location");
            let here = publish_snapshot(store, &snapshot(location))
                .await
                .expect("snapshot");
            let there = publish_snapshot(store, &snapshot(other))
                .await
                .expect("other snapshot");
            let limits =
                BTreeMap::from([("warehouse".to_owned(), NonZeroU32::new(2).expect("limit"))]);
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let mut running = request((location, here.snapshot_id), 1, 0, &["orders"]);
            running
                .job_concurrency_limits
                .insert("warehouse".into(), job_concurrency_slots(2, 100));
            let mut elsewhere = request((other, there.snapshot_id), 2, 0, &["products"]);
            elsewhere
                .job_concurrency_limits
                .insert("warehouse".into(), job_concurrency_slots(1, 100));
            for input in [&running, &elsewhere] {
                queue(store, input).await;
                claim_next_run::<SqlRunHost>(store, &lease, &limits, None)
                    .await
                    .expect("claim")
                    .expect("claimable");
            }
            let mut blocked = request((location, here.snapshot_id), 3, 0, &["customers", "orders"]);
            blocked
                .job_concurrency_limits
                .insert("warehouse".into(), job_concurrency_slots(1, 100));
            let mut urgent = request((location, here.snapshot_id), 4, 5, &["inventory"]);
            urgent
                .job_concurrency_limits
                .insert("warehouse".into(), job_concurrency_slots(1, 100));
            let free = request((location, here.snapshot_id), 5, 0, &["products"]);
            for input in [&blocked, &urgent, &free] {
                queue(store, input).await;
            }
            let transaction = begin(store, TransactionMode::Read).await.expect("read");
            let (transaction, (listed, _)) = list_runs_in::<SqlRunHost>(
                transaction,
                (location, "development"),
                RunsListing::Queue(100),
            )
            .await
            .expect("queue");
            commit(transaction).await.expect("commit");
            let slot = QueueWait::JobConcurrencyLimitFull {
                job_concurrency_limit: "warehouse".into(),
                holders: vec![running.run_id],
            };
            let expected = [
                (
                    urgent.run_id,
                    RunQueueState {
                        position: 1,
                        waits: vec![slot.clone()],
                    },
                ),
                (
                    blocked.run_id,
                    RunQueueState {
                        position: 2,
                        waits: vec![
                            slot,
                            QueueWait::EarlierRun {
                                run_id: Some(urgent.run_id),
                                job_concurrency_limit: "warehouse".into(),
                            },
                        ],
                    },
                ),
                (
                    free.run_id,
                    RunQueueState {
                        position: 3,
                        waits: Vec::new(),
                    },
                ),
            ];
            assert_eq!(
                listed.iter().map(|run| run.run_id).collect::<Vec<_>>(),
                test_case.expected_claim_order.map(Uuid::from_u128),
                "{}",
                test_case.description
            );
            let actual: Vec<_> = listed
                .into_iter()
                .map(|run| (run.run_id, run.queue.expect("queue state")))
                .collect();
            assert_eq!(actual, expected, "{}", test_case.description);
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_two_targets_on_one_duckdb_file_when_claiming_then_runs_take_the_file_one_at_a_time_and_another_location_is_not_held()
 {
    let test_cases = [
        DatabaseFileClaimTestCase {
            description: "SQLite store serialises one location's runs on a file",
            backend: Backend::Sqlite,
            expected_claim_order: [1, 3, 2, 4],
        },
        DatabaseFileClaimTestCase {
            description: "PostgreSQL store serialises one location's runs on a file",
            backend: Backend::Postgres,
            expected_claim_order: [1, 3, 2, 4],
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let file = "/srv/orders/warehouse.duckdb";
            let location = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            let other = create_location(store, "returns", "test-admin")
                .await
                .expect("other location");
            let development = publish_on_file(store, (location, "development", file)).await;
            let staging = publish_on_file(store, (location, "staging", file)).await;
            let elsewhere = publish_on_file(store, (other, "development", file)).await;
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let limits = BTreeMap::new();
            let first = request((location, development), 1, 0, &["orders"]);
            queue(store, &first).await;
            let mut claimed = vec![
                claim_next_run::<SqlRunHost>(store, &lease, &limits, None)
                    .await
                    .expect("claim")
                    .expect("claimable"),
            ];
            let mut on_staging = request((location, staging), 2, 0, &["customers"]);
            on_staging.target = "staging".into();
            let other_location = request((other, elsewhere), 3, 0, &["products"]);
            let behind = request((location, development), 4, 0, &["inventory"]);
            for input in [&on_staging, &other_location, &behind] {
                queue(store, input).await;
            }
            claimed.extend(
                claim_next_run::<SqlRunHost>(store, &lease, &limits, None)
                    .await
                    .expect("claim elsewhere"),
            );
            let mut order: Vec<u128> = claimed
                .iter()
                .map(|claim| claim.request.run_id.as_u128())
                .collect();
            assert!(
                claim_next_run::<SqlRunHost>(store, &lease, &limits, None)
                    .await
                    .expect("claim while the file is held")
                    .is_none(),
                "{}: no second run of the location opens the file",
                test_case.description
            );
            let mut queues = Vec::new();
            for target in ["development", "staging"] {
                let transaction = begin(store, TransactionMode::Read).await.expect("read");
                let (transaction, (listed, _)) = list_runs_in::<SqlRunHost>(
                    transaction,
                    (location, target),
                    RunsListing::Queue(100),
                )
                .await
                .expect("queue");
                commit(transaction).await.expect("commit");
                queues.extend(
                    listed
                        .into_iter()
                        .map(|run| (run.run_id, run.queue.expect("queue state").waits)),
                );
            }
            assert_eq!(
                queues,
                vec![
                    (
                        behind.run_id,
                        vec![
                            QueueWait::DatabaseFile {
                                file: file.into(),
                                holders: vec![first.run_id],
                            },
                            QueueWait::EarlierFileRun {
                                run_id: None,
                                file: file.into(),
                            },
                        ],
                    ),
                    (
                        on_staging.run_id,
                        vec![QueueWait::DatabaseFile {
                            file: file.into(),
                            holders: Vec::new(),
                        }],
                    ),
                ],
                "{}: the holder in another target is not named",
                test_case.description
            );
            for _ in 0..2 {
                let holder = claimed
                    .iter()
                    .find(|claim| claim.request.location_id == location)
                    .cloned()
                    .expect("a run of the location holds the file");
                succeed(store, &holder).await;
                claimed.retain(|claim| claim.request.run_id != holder.request.run_id);
                let next = claim_next_run::<SqlRunHost>(store, &lease, &limits, None)
                    .await
                    .expect("claim after the file is free")
                    .expect("claimable");
                order.push(next.request.run_id.as_u128());
                claimed.push(next);
            }
            assert_eq!(
                order, test_case.expected_claim_order,
                "{}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_group_members_waiting_for_an_earlier_member_when_claiming_then_a_claim_costs_the_same_with_ten_or_a_hundred_waiting()
 {
    let test_cases = [
        WaitingMembersClaimTestCase {
            description: "SQLite reads the group once per claim",
            backend: Backend::Sqlite,
            expected_claimed: false,
        },
        WaitingMembersClaimTestCase {
            description: "PostgreSQL reads the group once per claim",
            backend: Backend::Postgres,
            expected_claimed: false,
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(few) = open_test_store(test_case.backend).await else {
                return;
            };
            migrate_store(&few.store).await.expect("migrate");
            let ten = waiting_member_claim(&few.store, 10).await;
            close_test_store(few).await;
            let many = open_test_store(test_case.backend)
                .await
                .expect("second store");
            migrate_store(&many.store).await.expect("migrate");
            let hundred = waiting_member_claim(&many.store, 100).await;
            close_test_store(many).await;
            assert_eq!(
                [ten, hundred],
                [(test_case.expected_claimed, ten.1); 2],
                "{}: a claim that passes over a hundred waiting members issues as many statements as one passing over ten",
                test_case.description
            );
        });
    }
}

#[test]
fn given_a_member_the_claim_fails_when_a_later_member_runs_after_it_whatever_happens_then_the_same_claim_takes_that_member()
 {
    let test_cases = [
        FailedUpstreamClaimTestCase {
            description: "SQLite reads the group again after failing one of its members",
            backend: Backend::Sqlite,
            expected_claimed: Some("downstream_job"),
        },
        FailedUpstreamClaimTestCase {
            description: "PostgreSQL reads the group again after failing one of its members",
            backend: Backend::Postgres,
            expected_claimed: Some("downstream_job"),
        },
    ];
    for test_case in test_cases {
        run(async {
            let fixture = open_test_store(test_case.backend)
                .await
                .expect("required backend");
            migrate_store(&fixture.store).await.expect("migrate");
            let claimed = claim_after_failing_upstream(&fixture.store).await;
            close_test_store(fixture).await;
            assert_eq!(
                claimed.as_deref(),
                test_case.expected_claimed,
                "{}: a member waiting for one the claim failed starts in that claim, as the failed member has ended",
                test_case.description
            );
        });
    }
}
