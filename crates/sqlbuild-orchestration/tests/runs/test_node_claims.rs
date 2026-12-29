//! A run is admitted with the nodes that are free and waits for each held one; a node the run gives up passes at once to the run that waited longest.

use crate::authorization::models::Action;
use crate::runs::models::SqlRunHost;
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};

use serde_json::json;

use uuid::Uuid;

use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::main::listings::list_runs::list_runs;
use crate::runs::main::requests::request_job_run::request_job_run;
use crate::runs::models::{JobRunRequest, RunChange};
use crate::runs::tests::claim_helpers::{
    finish, holders, keys, named_claims, node_finished, owned, report, stage, succeed, waiters,
};
use crate::runs::tests::helpers::{queue, request, snapshot};
use crate::runs::tests::monitor_helpers::{age_heartbeat, start_run};
use crate::runs::tests::retry_helpers::{run_record, start_group_case, view_only};
use crate::runs::tests::test_types::{
    GroupMemberWriteClaimTestCase, MidRunRerunTestCase, OverlappingRunsTestCase,
    WaitEventsTestCase, WaitingForTestCase, WaitingHeartbeatTestCase,
};
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_auth::access::main::people::bootstrap_user::bootstrap_user;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::groups::models::RunStatus;
use dagnet_server::lost_runs::models::StaleClaimTimeout;
use dagnet_server::runs::constants::NODE_WAITS_CLEARED_EVENT;
use dagnet_server::runs::constants::NODE_WAITS_EVENT;
use dagnet_server::runs::main::execution::advance_groups::advance_groups;
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use dagnet_server::runs::main::execution::monitor_runs::monitor_runs;
use dagnet_server::runs::main::person::read_person_run_events::read_person_run_events;
use dagnet_server::runs::models::NodeWait;
use dagnet_server::runs::models::RunOutcome;
use dagnet_server::runs::models::{NodeOutcome, RunOrigin};
use dagnet_store::store::testing::STATEMENTS;

#[test]
fn given_a_node_failing_mid_run_when_a_rerun_of_it_and_its_blocked_descendant_arrives_then_it_builds_while_the_active_run_keeps_building()
 {
    let test_cases = [
        MidRunRerunTestCase {
            description: "SQLite rerun takes the failed node and its blocked descendant mid-run",
            backend: Backend::Sqlite,
            expected_waiting: &["orders", "products"],
            expected_handed_over: &[("customers", 1), ("orders", 2), ("products", 2)],
            expected_statuses: &[(1, RunStatus::Running), (2, RunStatus::Success)],
            expected_still_held: &[("customers", 1)],
        },
        MidRunRerunTestCase {
            description: "PostgreSQL rerun takes the failed node and its blocked descendant mid-run",
            backend: Backend::Postgres,
            expected_waiting: &["orders", "products"],
            expected_handed_over: &[("customers", 1), ("orders", 2), ("products", 2)],
            expected_statuses: &[(1, RunStatus::Running), (2, RunStatus::Success)],
            expected_still_held: &[("customers", 1)],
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
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let limits = BTreeMap::new();
            let mut active = request(scope, 1, 0, &["customers", "orders", "products"]);
            active.job_key = Some("nightly_job".into());
            queue(store, &active).await;
            let active = claim_next_run::<SqlRunHost>(store, &lease, &limits, None)
                .await
                .expect("claim")
                .expect("the active run starts");
            report(store, &active, RunChange::Started).await;
            report(
                store,
                &active,
                RunChange::NodeStarted {
                    node_key: "customers".into(),
                },
            )
            .await;
            report(store, &active, node_finished("orders", NodeOutcome::Failed)).await;

            let mut rerun = request(scope, 2, 0, &["orders", "products"]);
            rerun.job_key = Some("nightly_job".into());
            rerun.origin = RunOrigin::Rerun;
            rerun.rerun_of_run_id = Some(active.request.run_id);
            queue(store, &rerun).await;
            let rerun = claim_next_run::<SqlRunHost>(store, &lease, &limits, None)
                .await
                .expect("claim")
                .expect("a rerun starts while its job's run is still running");
            assert_eq!(
                dagnet_server::health::models::Liveness::from(store)
                    .heartbeat::<crate::runs::models::SqlRunHost>(
                        (rerun.request.run_id, rerun.claim_id),
                        StaleClaimTimeout::default()
                    )
                    .await
                    .expect("heartbeat")
                    .waiting_nodes,
                keys(test_case.expected_waiting),
                "{}: the rerun waits while the active run holds the failed node and its blocked descendant",
                test_case.description
            );

            report(
                store,
                &active,
                RunChange::ClaimsReleased {
                    node_keys: keys(test_case.expected_waiting),
                },
            )
            .await;
            assert!(
                dagnet_server::health::models::Liveness::from(store)
                    .heartbeat::<crate::runs::models::SqlRunHost>(
                        (rerun.request.run_id, rerun.claim_id),
                        StaleClaimTimeout::default()
                    )
                    .await
                    .expect("heartbeat")
                    .waiting_nodes
                    .is_empty(),
                "{}: the released nodes pass to the rerun at once",
                test_case.description
            );
            assert_eq!(
                holders(store).await,
                owned(test_case.expected_handed_over),
                "{}",
                test_case.description
            );

            report(store, &rerun, RunChange::Started).await;
            for node in test_case.expected_waiting {
                report(store, &rerun, node_finished(node, NodeOutcome::Success)).await;
            }
            report(
                store,
                &rerun,
                RunChange::Finished {
                    outcome: RunOutcome::Success,
                    reason: "rebuilt".into(),
                    reason_code: None,
                    exit_code: Some(0),
                    help: None,
                },
            )
            .await;
            let statuses: BTreeMap<u128, RunStatus> =
                list_runs(store, (location, "development"), 10)
                    .await
                    .expect("runs")
                    .runs
                    .into_iter()
                    .map(|run| (run.run_id.as_u128(), run.status))
                    .collect();
            assert_eq!(
                statuses,
                test_case.expected_statuses.iter().copied().collect(),
                "{}: the rerun finished while the active run keeps building",
                test_case.description
            );
            assert_eq!(
                holders(store).await,
                owned(test_case.expected_still_held),
                "{}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_runs_overlapping_in_a_cycle_when_one_fails_and_retries_then_every_run_gets_its_nodes_in_claim_order_and_finishes()
 {
    let test_cases = [
        OverlappingRunsTestCase {
            description: "SQLite runs overlapping in a cycle, with a retry, all finish",
            backend: Backend::Sqlite,
            expected_admitted: (
                &[
                    ("customers", "job"),
                    ("orders", "job"),
                    ("products", "second"),
                ],
                &[
                    ("customers", &["third"]),
                    ("orders", &["second"]),
                    ("products", &["third"]),
                ],
            ),
            expected_after_failure: (
                &[
                    ("customers", "third"),
                    ("orders", "second"),
                    ("products", "second"),
                ],
                &[
                    ("customers", &["retry"]),
                    ("orders", &["retry"]),
                    ("products", &["third"]),
                ],
            ),
            expected_after_second: (
                &[
                    ("customers", "third"),
                    ("orders", "retry"),
                    ("products", "third"),
                ],
                &[("customers", &["retry"])],
            ),
            expected_after_third: (&[("customers", "retry"), ("orders", "retry")], &[]),
            expected_statuses: &[
                ("job", RunStatus::Failed),
                ("retry", RunStatus::Success),
                ("second", RunStatus::Success),
                ("third", RunStatus::Success),
            ],
        },
        OverlappingRunsTestCase {
            description: "PostgreSQL runs overlapping in a cycle, with a retry, all finish",
            backend: Backend::Postgres,
            expected_admitted: (
                &[
                    ("customers", "job"),
                    ("orders", "job"),
                    ("products", "second"),
                ],
                &[
                    ("customers", &["third"]),
                    ("orders", &["second"]),
                    ("products", &["third"]),
                ],
            ),
            expected_after_failure: (
                &[
                    ("customers", "third"),
                    ("orders", "second"),
                    ("products", "second"),
                ],
                &[
                    ("customers", &["retry"]),
                    ("orders", &["retry"]),
                    ("products", &["third"]),
                ],
            ),
            expected_after_second: (
                &[
                    ("customers", "third"),
                    ("orders", "retry"),
                    ("products", "third"),
                ],
                &[("customers", &["retry"])],
            ),
            expected_after_third: (&[("customers", "retry"), ("orders", "retry")], &[]),
            expected_statuses: &[
                ("job", RunStatus::Failed),
                ("retry", RunStatus::Success),
                ("second", RunStatus::Success),
                ("third", RunStatus::Success),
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
            let location = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            let mut input = snapshot(location);
            input.documents.insert(
                "jobs".into(),
                json!({"orders_job": {"description": "Build orders", "selection": ["customers", "orders"],
                    "on_failure": {"retries": 1, "retry_delay_seconds": 0}}}),
            );
            let published = publish_snapshot(store, &input).await.expect("publish");
            let scope = (location, published.snapshot_id);
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let limits = BTreeMap::new();
            let context = AuditContext {
                actor: "test-operator".into(),
                granting_role: "control-store-owner".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            let job_run = JobRunRequest {
                run_id: Uuid::now_v7(),
                location_id: location,
                target: "development".into(),
                job_key: "orders_job".into(),
                reason: "Build".into(),
                priority: 0,
                window: None,
                full_refresh: false,
                select: Vec::new(),
                exclude: Vec::new(),
            };
            request_job_run(store, (&context, None), &job_run)
                .await
                .expect("request the job");
            let job = claim_next_run::<SqlRunHost>(store, &lease, &limits, None)
                .await
                .expect("claim")
                .expect("the job run starts");
            queue(store, &request(scope, 2, 0, &["orders", "products"])).await;
            let second = claim_next_run::<SqlRunHost>(store, &lease, &limits, None)
                .await
                .expect("claim")
                .expect("the second run starts");
            queue(store, &request(scope, 3, 0, &["products", "customers"])).await;
            let third = claim_next_run::<SqlRunHost>(store, &lease, &limits, None)
                .await
                .expect("claim")
                .expect("the third run starts");
            let mut names = BTreeMap::from([
                (job.request.run_id.as_u128(), "job"),
                (2, "second"),
                (3, "third"),
            ]);
            assert_eq!(
                named_claims(store, &names).await,
                stage(test_case.expected_admitted),
                "{}: each run takes the free nodes and waits for the rest",
                test_case.description
            );

            finish(store, &job, (NodeOutcome::Failed, RunOutcome::Failed)).await;
            let retry = claim_next_run::<SqlRunHost>(store, &lease, &limits, None)
                .await
                .expect("claim")
                .expect("the job's retry starts");
            assert!(retry.request.retry.is_some(), "{}", test_case.description);
            names.insert(retry.request.run_id.as_u128(), "retry");
            assert_eq!(
                named_claims(store, &names).await,
                stage(test_case.expected_after_failure),
                "{}: the failed run's nodes pass to their earliest waiters; the retry queues behind them",
                test_case.description
            );

            succeed(store, &second).await;
            assert_eq!(
                named_claims(store, &names).await,
                stage(test_case.expected_after_second),
                "{}",
                test_case.description
            );
            succeed(store, &third).await;
            assert_eq!(
                named_claims(store, &names).await,
                stage(test_case.expected_after_third),
                "{}: the retry ends up holding everything it writes",
                test_case.description
            );
            succeed(store, &retry).await;
            assert_eq!(
                named_claims(store, &names).await,
                stage((&[], &[])),
                "{}",
                test_case.description
            );
            let statuses: BTreeMap<&str, RunStatus> =
                list_runs(store, (location, "development"), 10)
                    .await
                    .expect("runs")
                    .runs
                    .into_iter()
                    .map(|run| (names[&run.run_id.as_u128()], run.status))
                    .collect();
            assert_eq!(
                statuses,
                test_case.expected_statuses.iter().copied().collect(),
                "{}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_run_waiting_on_held_nodes_when_listing_runs_then_waiting_for_names_the_holder_in_one_statement_until_released()
 {
    let test_cases = [
        WaitingForTestCase {
            description: "SQLite run list names the holder of each node a run waits for",
            backend: Backend::Sqlite,
            nodes: 10000,
            expected_last_node: "node_9999",
        },
        WaitingForTestCase {
            description: "PostgreSQL run list names the holder of each node a run waits for",
            backend: Backend::Postgres,
            nodes: 10000,
            expected_last_node: "node_9999",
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
            let names: Vec<String> = (0..test_case.nodes)
                .map(|node| format!("node_{node:04}"))
                .collect();
            let mut input = snapshot(location);
            let model = input.nodes["orders"].clone();
            input
                .nodes
                .extend(names.iter().map(|node| (node.clone(), model.clone())));
            let published = publish_snapshot(store, &input).await.expect("snapshot");
            let scope = (location, published.snapshot_id);
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let limits = BTreeMap::new();
            let nodes: Vec<&str> = names.iter().map(String::as_str).collect();
            let mut refresh = request(scope, 1, 0, &nodes);
            refresh.job_key = Some("orders_refresh_job".into());
            queue(store, &refresh).await;
            let holder = claim_next_run::<SqlRunHost>(store, &lease, &limits, None)
                .await
                .expect("claim")
                .expect("the holder starts");
            report(store, &holder, RunChange::Started).await;
            queue(store, &request(scope, 2, 0, &nodes)).await;
            claim_next_run::<SqlRunHost>(store, &lease, &limits, None)
                .await
                .expect("claim")
                .expect("the waiting run starts");
            let listed = || async {
                STATEMENTS
                    .scope(Cell::new(0), async {
                        let runs = list_runs(store, (location, "development"), 10)
                            .await
                            .expect("runs")
                            .runs;
                        let waiting: Vec<NodeWait> = runs
                            .into_iter()
                            .find(|run| run.run_id.as_u128() == 2)
                            .expect("waiting run")
                            .waiting_for;
                        (waiting, STATEMENTS.with(Cell::get))
                    })
                    .await
            };
            let (all, all_statements) = listed().await;
            assert_eq!(
                all,
                names
                    .iter()
                    .map(|node| NodeWait {
                        node_key: node.clone(),
                        run_id: Some(holder.request.run_id),
                        job_key: Some("orders_refresh_job".into()),
                        kind: None,
                        requested_at: None,
                    })
                    .collect::<Vec<_>>(),
                "{}: every waited-for node names its holder and the holder's job",
                test_case.description
            );
            let released = |node_keys: BTreeSet<String>| {
                let holder = &holder;
                async move {
                    STATEMENTS
                        .scope(Cell::new(0), async {
                            report(store, holder, RunChange::ClaimsReleased { node_keys }).await;
                            STATEMENTS.with(Cell::get)
                        })
                        .await
                }
            };
            let many_released = released(keys(&nodes[..test_case.nodes - 1])).await;
            let (last, last_statements) = listed().await;
            assert_eq!(
                last,
                vec![NodeWait {
                    node_key: test_case.expected_last_node.into(),
                    run_id: Some(holder.request.run_id),
                    job_key: Some("orders_refresh_job".into()),
                    kind: None,
                    requested_at: None,
                }],
                "{}: released nodes are no longer waited for",
                test_case.description
            );
            assert_eq!(
                all_statements, last_statements,
                "{}: the run list reads waits in statements that do not grow per node",
                test_case.description
            );
            assert_eq!(
                released(keys(&[test_case.expected_last_node])).await,
                many_released,
                "{}: handing nodes over takes statements that do not grow per node",
                test_case.description
            );
            assert!(
                listed().await.0.is_empty(),
                "{}: nothing is waited for once every claim is released",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_run_waiting_on_a_held_node_when_the_holder_releases_it_then_the_log_records_the_wait_and_its_release()
 {
    let test_cases = [
        WaitEventsTestCase {
            description: "SQLite log names a holder in the waiting run's location",
            backend: Backend::Sqlite,
            holder_location: 0,
            expected_holder: Some(1),
        },
        WaitEventsTestCase {
            description: "SQLite log leaves a holder in another location unnamed",
            backend: Backend::Sqlite,
            holder_location: 1,
            expected_holder: None,
        },
        WaitEventsTestCase {
            description: "PostgreSQL log names a holder in the waiting run's location",
            backend: Backend::Postgres,
            holder_location: 0,
            expected_holder: Some(1),
        },
        WaitEventsTestCase {
            description: "PostgreSQL log leaves a holder in another location unnamed",
            backend: Backend::Postgres,
            holder_location: 1,
            expected_holder: None,
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let mut scopes = Vec::new();
            for name in ["orders", "inventory"] {
                let location = create_location(store, name, "test-admin")
                    .await
                    .expect("location");
                let published = publish_snapshot(store, &snapshot(location))
                    .await
                    .expect("snapshot");
                scopes.push((location, published.snapshot_id));
            }
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let limits = BTreeMap::new();
            queue(
                store,
                &request(scopes[test_case.holder_location], 1, 0, &["orders"]),
            )
            .await;
            let holder = claim_next_run::<SqlRunHost>(store, &lease, &limits, None)
                .await
                .expect("claim")
                .expect("the holder starts");
            report(store, &holder, RunChange::Started).await;
            queue(store, &request(scopes[0], 2, 0, &["orders", "customers"])).await;
            let waiter = claim_next_run::<SqlRunHost>(store, &lease, &limits, None)
                .await
                .expect("claim")
                .expect("the waiting run starts");
            report(
                store,
                &holder,
                RunChange::ClaimsReleased {
                    node_keys: keys(&["orders"]),
                },
            )
            .await;
            let context = AuditContext {
                actor: "test-operator".into(),
                granting_role: "control-store-owner".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            let admin = bootstrap_user(store, &context, "orders-admin")
                .await
                .expect("administrator");
            let events = read_person_run_events::<Action, SqlRunHost>(
                store,
                (&context, admin),
                (
                    (scopes[0].0, "development", waiter.request.run_id),
                    (0, 1000, &[]),
                ),
                DefaultRole::None,
            )
            .await
            .expect("events")
            .expect("run");
            let waits: Vec<(String, Option<Vec<NodeWait>>)> = events
                .into_iter()
                .filter(|event| event.event_type.starts_with("run_node_waits"))
                .map(|event| (event.event_type, event.node_waits))
                .collect();
            assert_eq!(
                waits,
                [NODE_WAITS_EVENT, NODE_WAITS_CLEARED_EVENT]
                    .map(|kind| (
                        kind.to_owned(),
                        Some(vec![NodeWait {
                            node_key: "orders".into(),
                            run_id: test_case.expected_holder.map(Uuid::from_u128),
                            job_key: None,
                            kind: None,
                            requested_at: None,
                        }])
                    ))
                    .to_vec(),
                "{}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_run_waiting_on_a_silent_holder_when_monitoring_then_only_the_holder_misses_its_heartbeat()
 {
    let test_cases = [
        WaitingHeartbeatTestCase {
            description: "SQLite waiting run stays running while its holder goes silent",
            backend: Backend::Sqlite,
            expected_statuses: [RunStatus::Unresponsive, RunStatus::Running],
        },
        WaitingHeartbeatTestCase {
            description: "PostgreSQL waiting run stays running while its holder goes silent",
            backend: Backend::Postgres,
            expected_statuses: [RunStatus::Unresponsive, RunStatus::Running],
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
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let holder = start_run(store, &lease, &request(scope, 1, 0, &["orders"])).await;
            let waiter = start_run(store, &lease, &request(scope, 2, 0, &["orders"])).await;
            for run in [&holder, &waiter] {
                age_heartbeat(store, run.request.run_id, 50).await;
            }
            let heartbeat = dagnet_server::health::models::Liveness::from(store)
                .heartbeat::<crate::runs::models::SqlRunHost>(
                    (waiter.request.run_id, waiter.claim_id),
                    StaleClaimTimeout::default(),
                )
                .await
                .expect("the waiting run heartbeats");
            assert_eq!(
                heartbeat.waiting_nodes,
                keys(&["orders"]),
                "{}: the heartbeat tells the waiting run what it still waits for",
                test_case.description
            );
            monitor_runs::<SqlRunHost>(store, &lease)
                .await
                .expect("monitor");
            let runs = list_runs(store, (location, "development"), 10)
                .await
                .expect("runs")
                .runs;
            let status = |id: u128| {
                runs.iter()
                    .find(|run| run.run_id.as_u128() == id)
                    .expect("listed run")
            };
            assert_eq!(
                [status(1).status, status(2).status],
                test_case.expected_statuses,
                "{}: waiting is not a missed heartbeat",
                test_case.description
            );
            assert_eq!(
                status(2).waiting_for,
                vec![NodeWait {
                    node_key: "orders".into(),
                    run_id: Some(holder.request.run_id),
                    job_key: None,
                    kind: None,
                    requested_at: None,
                }],
                "{}: the waiting run still names the silent holder",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_group_member_writing_a_node_another_run_holds_when_it_is_claimed_then_it_waits_and_takes_the_node_when_that_run_ends()
 {
    let test_cases = [
        GroupMemberWriteClaimTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_while_held: (
                BTreeMap::from([("orders", "orders_refresh_job")]),
                BTreeMap::from([("orders", vec!["marts_job"])]),
            ),
            expected_after_release: (BTreeMap::from([("orders", "marts_job")]), BTreeMap::new()),
            expected_group: RunStatus::Success,
        },
        GroupMemberWriteClaimTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_while_held: (
                BTreeMap::from([("orders", "orders_refresh_job")]),
                BTreeMap::from([("orders", vec!["marts_job"])]),
            ),
            expected_after_release: (BTreeMap::from([("orders", "marts_job")]), BTreeMap::new()),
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
            let started =
                start_group_case(store, ("group_member_write_claim.json", false, view_only()))
                    .await;
            let (limits, lease) = (BTreeMap::new(), &started.lease);
            let scope = (started.location_id, "development");
            request_job_run(
                store,
                (&started.context, None),
                &JobRunRequest {
                    run_id: Uuid::now_v7(),
                    location_id: started.location_id,
                    target: "development".into(),
                    job_key: "orders_refresh_job".into(),
                    reason: "Refresh orders".into(),
                    priority: 0,
                    window: None,
                    full_refresh: false,
                    select: Vec::new(),
                    exclude: Vec::new(),
                },
            )
            .await
            .expect("request the refresh");
            let refresh = claim_next_run::<SqlRunHost>(store, lease, &limits, Some(scope))
                .await
                .expect("claim the refresh")
                .expect("refresh ready");
            succeed(store, &started.staging).await;
            advance_groups::<SqlRunHost>(store, lease, (&limits, scope))
                .await
                .expect("advance after staging");
            let marts = claim_next_run::<SqlRunHost>(store, lease, &limits, Some(scope))
                .await
                .expect("claim marts")
                .expect("marts ready");
            let jobs: BTreeMap<u128, String> = [&refresh, &marts]
                .into_iter()
                .map(|claim| {
                    (
                        claim.request.run_id.as_u128(),
                        claim.request.job_key.clone().expect("job"),
                    )
                })
                .collect();
            let claims = async || {
                let held: BTreeMap<String, String> = holders(store)
                    .await
                    .into_iter()
                    .map(|(node, run)| (node, jobs[&run].clone()))
                    .collect();
                let waiting: BTreeMap<String, Vec<String>> = waiters(store)
                    .await
                    .into_iter()
                    .map(|(node, runs)| (node, runs.iter().map(|run| jobs[run].clone()).collect()))
                    .collect();
                (held, waiting)
            };
            let expected = |(held, waiting): &(
                BTreeMap<&'static str, &'static str>,
                BTreeMap<&'static str, Vec<&'static str>>,
            )| {
                (
                    held.iter()
                        .map(|(node, job)| ((*node).to_owned(), (*job).to_owned()))
                        .collect::<BTreeMap<_, _>>(),
                    waiting
                        .iter()
                        .map(|(node, jobs)| {
                            (
                                (*node).to_owned(),
                                jobs.iter().map(|job| (*job).to_owned()).collect::<Vec<_>>(),
                            )
                        })
                        .collect::<BTreeMap<_, _>>(),
                )
            };
            assert_eq!(
                claims().await,
                expected(&test_case.expected_while_held),
                "{}: the member waits for the node the refresh holds",
                test_case.description
            );
            succeed(store, &refresh).await;
            assert_eq!(
                claims().await,
                expected(&test_case.expected_after_release),
                "{}: the member takes the node once the refresh ends",
                test_case.description
            );
            succeed(store, &marts).await;
            for _ in 0..2 {
                advance_groups::<SqlRunHost>(store, lease, (&limits, scope))
                    .await
                    .expect("finish group");
            }
            assert_eq!(
                run_record(store, &started, started.group).await.status,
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
