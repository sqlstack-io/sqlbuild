//! Real database admission preserves completion orders, capacities and fair retries across replicas.

use crate::runs::models::SqlRunHost;
use dagnet_server::runs::main::execution::advance_groups::advance_groups;
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU32;

use crate::runs::main::{
    listings::list_runs::list_runs, requests::request_job_run::request_job_run,
};
use crate::runs::models::JobRunRequest;
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::groups::models::RunStatus;
use dagnet_server::runs::models::RunDispatch;
use serde_json::json;
use uuid::Uuid;

use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::lease_helpers::extend_lease_through_test;
use crate::control_store::tests::replica_helpers::second_store;
use crate::control_store::tests::store_helpers::costliest_writer_turn;
use crate::control_store::tests::store_helpers::{
    close_store, close_test_store, open_test_store, run,
};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::tests::claim_helpers::{slot_counts, succeed};
use crate::runs::tests::group_finish_helpers::cancel_run;
use crate::runs::tests::helpers::{job_concurrency_slots, one_slot_each, queue, request, snapshot};
use crate::runs::tests::test_types::{
    AdmissionParent, GroupAdmissionTestCase, GroupChildLimitTestCase, GroupDatabaseFileTestCase,
    GroupQueueTestCase, MixedAdmissionTestCase, RunLifecycleTestCase,
};

#[test]
fn given_mixed_physical_and_parent_waiters_when_admitting_then_priority_and_queue_order_win() {
    let test_cases = [
        MixedAdmissionTestCase {
            description: "higher-priority physical request precedes parent admission",
            physical_priority: 10,
            parent_priority: 1,
            expected_selections: ["inventory", "orders"],
        },
        MixedAdmissionTestCase {
            description: "earlier physical request wins at equal priority",
            physical_priority: 1,
            parent_priority: 1,
            expected_selections: ["inventory", "orders"],
        },
        MixedAdmissionTestCase {
            description: "higher-priority parent precedes physical request",
            physical_priority: 1,
            parent_priority: 10,
            expected_selections: ["orders", "inventory"],
        },
    ];
    for test_case in test_cases {
        for backend in [Backend::Sqlite, Backend::Postgres] {
            run(async {
                let Some(fixture) = open_test_store(backend).await else {
                    return;
                };
                let store = &fixture.store;
                migrate_store(store).await.expect("migrate");
                let location = create_location(store, "orders", "test-admin")
                    .await
                    .expect("location");
                let actor = AuditContext {
                    actor: "test-operator".into(),
                    granting_role: "control-store-owner".into(),
                    request_id: Uuid::now_v7(),
                    ip_address: None,
                };
                let mut input = snapshot(location);
                input.documents.insert(
                    "jobs".into(),
                    json!({"stage": {"description": "Build orders", "selection": ["orders"]}}),
                );
                input.documents.insert("groups".into(), json!({"daily": {"description": "Group orders", "selection": ["orders"], "job_concurrency_limits": {"warehouse": {"amount": 1, "limit": 100}}, "jobs": {"stage": []}}}));
                let published = publish_snapshot(store, &input).await.expect("publish");
                let mut physical = request(
                    (location, published.snapshot_id),
                    900,
                    test_case.physical_priority,
                    &["inventory"],
                );
                physical
                    .job_concurrency_limits
                    .insert("warehouse".into(), job_concurrency_slots(1, 100));
                queue(store, &physical).await;
                request_job_run(
                    store,
                    (&actor, None),
                    &JobRunRequest {
                        run_id: Uuid::from_u128(100),
                        location_id: location,
                        target: "development".into(),
                        job_key: "daily".into(),
                        reason: "Exercise mixed queue ordering".into(),
                        priority: test_case.parent_priority,
                        window: None,
                        full_refresh: false,
                        select: Vec::new(),
                        exclude: Vec::new(),
                    },
                )
                .await
                .expect("queue group");
                let lease = acquire_lease(store, (Uuid::now_v7(), None))
                    .await
                    .expect("elect")
                    .expect("leader");
                let limits =
                    BTreeMap::from([("warehouse".into(), NonZeroU32::new(1).expect("one"))]);
                let scope = (location, "development");
                for index in 0..test_case.expected_selections.len() {
                    advance_groups::<SqlRunHost>(store, &lease, (&limits, scope))
                        .await
                        .expect("advance");
                    let claim = claim_next_run::<SqlRunHost>(store, &lease, &limits, Some(scope))
                        .await
                        .expect("claim")
                        .expect(test_case.description);
                    assert_eq!(
                        claim.request.selection,
                        BTreeSet::from([test_case.expected_selections[index].into()]),
                        "{} {backend:?}",
                        test_case.description
                    );
                    assert_eq!(slot_counts(store).await.get("warehouse"), Some(&1));
                    succeed(store, &claim).await;
                }
                advance_groups::<SqlRunHost>(store, &lease, (&limits, scope))
                    .await
                    .expect("finish parent");
                assert!(
                    list_runs(store, scope, 10)
                        .await
                        .expect("runs")
                        .runs
                        .iter()
                        .all(|run| run.status == RunStatus::Success)
                );
                assert!(slot_counts(store).await.is_empty());
                close_test_store(fixture).await;
            });
        }
    }
}

#[test]
fn given_group_children_sharing_a_limit_of_one_when_claiming_then_they_run_one_at_a_time() {
    let test_cases = [
        GroupChildLimitTestCase {
            description: "SQLite children share the group's warehouse slot in turn",
            backend: Backend::Sqlite,
            expected_claimed_together: 1,
            expected_jobs: BTreeSet::from(["load_customers", "load_inventory"]),
        },
        GroupChildLimitTestCase {
            description: "PostgreSQL children share the group's warehouse slot in turn",
            backend: Backend::Postgres,
            expected_claimed_together: 1,
            expected_jobs: BTreeSet::from(["load_customers", "load_inventory"]),
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let actor = AuditContext {
                actor: "test-operator".into(),
                granting_role: "control-store-owner".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            let location = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            let mut input = snapshot(location);
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../benchmarks/duckshop/edge_cases/orchestration/group_shared_limit.json");
            let case: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(path).expect("DuckShop group"))
                    .expect("group case");
            input.documents.insert("jobs".into(), case["jobs"].clone());
            input
                .documents
                .insert("groups".into(), case["groups"].clone());
            publish_snapshot(store, &input).await.expect("publish");
            request_job_run(
                store,
                (&actor, None),
                &JobRunRequest {
                    run_id: Uuid::now_v7(),
                    location_id: location,
                    target: "development".into(),
                    job_key: "daily".into(),
                    reason: "Load the warehouse once".into(),
                    priority: 1,
                    window: None,
                    full_refresh: false,
                    select: Vec::new(),
                    exclude: Vec::new(),
                },
            )
            .await
            .expect("queue group");
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let limits = BTreeMap::from([("warehouse".to_owned(), NonZeroU32::MIN)]);
            let dispatch = RunDispatch::from(Some((location, "development")));
            advance_groups::<SqlRunHost>(store, &lease, (&limits, dispatch))
                .await
                .expect("admit group");
            let mut first = Vec::new();
            for _ in 0..3 {
                first.extend(
                    claim_next_run::<SqlRunHost>(store, &lease, &limits, dispatch)
                        .await
                        .expect("claim"),
                );
            }
            assert_eq!(
                first.len(),
                test_case.expected_claimed_together,
                "{}: one child holds the warehouse slot",
                test_case.description
            );
            assert_eq!(
                slot_counts(store).await,
                BTreeMap::from([("warehouse".to_owned(), 1)])
            );
            succeed(store, &first[0]).await;
            first.extend(
                claim_next_run::<SqlRunHost>(store, &lease, &limits, dispatch)
                    .await
                    .expect("claim after finish"),
            );
            assert_eq!(
                first
                    .iter()
                    .map(|claim| claim.request.job_key.as_deref().unwrap_or_default())
                    .collect::<BTreeSet<_>>(),
                test_case.expected_jobs,
                "{}: the other child runs once the slot is free",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_an_unserved_queued_group_when_dispatching_an_eligible_scope_then_unknown_child_limits_do_not_block_it()
 {
    let test_cases = [
        RunLifecycleTestCase {
            description: "SQLite dispatch excludes unserved prospective demand",
            backend: Backend::Sqlite,
            expected_status: RunStatus::Success,
        },
        RunLifecycleTestCase {
            description: "PostgreSQL dispatch excludes unserved prospective demand",
            backend: Backend::Postgres,
            expected_status: RunStatus::Success,
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let actor = AuditContext {
                actor: "test-operator".into(),
                granting_role: "control-store-owner".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            let unserved = create_location(store, "inventory", "test-admin")
                .await
                .expect("unserved location");
            let served = create_location(store, "orders", "test-admin")
                .await
                .expect("served location");
            for location in [unserved, served] {
                let mut input = snapshot(location);
                input.documents.insert("jobs".into(), json!({"stage": {"description": "Build orders", "selection": ["orders"], "job_concurrency_limits": if location == unserved {one_slot_each(&["inventory_limit"])} else {json!({})}}}));
                input.documents.insert("groups".into(), json!({"daily": {"description": "Group orders", "selection": ["orders"], "jobs": {"stage": []}}}));
                publish_snapshot(store, &input).await.expect("publish");
                request_job_run(
                    store,
                    (&actor, None),
                    &JobRunRequest {
                        run_id: location,
                        location_id: location,
                        target: "development".into(),
                        job_key: "daily".into(),
                        reason: "Exercise launcher eligibility".into(),
                        priority: 1,
                        window: None,
                        full_refresh: false,
                        select: Vec::new(),
                        exclude: Vec::new(),
                    },
                )
                .await
                .expect("queue group");
            }
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let limits = BTreeMap::new();
            let eligible = BTreeSet::from([(served, "development".into())]);
            let dispatch = RunDispatch {
                scope: Some((served, "development")),
                eligible: Some(&eligible),
            };
            advance_groups::<SqlRunHost>(store, &lease, (&limits, dispatch))
                .await
                .expect("eligible parent advances");
            let claim = claim_next_run::<SqlRunHost>(store, &lease, &limits, dispatch)
                .await
                .expect("eligible dispatch")
                .expect("eligible child");
            assert_eq!(claim.request.location_id, served);
            succeed(store, &claim).await;
            advance_groups::<SqlRunHost>(store, &lease, (&limits, dispatch))
                .await
                .expect("finish eligible parent");
            assert!(
                list_runs(store, (served, "development"), 10)
                    .await
                    .expect("served runs")
                    .runs
                    .iter()
                    .all(|run| run.status == test_case.expected_status),
                "{}",
                test_case.description
            );
            assert!(
                list_runs(store, (unserved, "development"), 10)
                    .await
                    .expect("unserved runs")
                    .runs
                    .iter()
                    .all(|run| run.status == RunStatus::Queued)
            );
            assert!(slot_counts(store).await.is_empty());
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_capacity_and_multistage_cycles_when_replicas_admit_and_resume_groups_then_every_group_finishes_within_limits()
 {
    let test_cases = [
        GroupAdmissionTestCase {
            description: "capacity two admits both groups with every child limit",
            limits: &[("orders_limit", 2), ("inventory_limit", 2)],
            parents: &[
                AdmissionParent {
                    holds: &["orders_limit"],
                    children: &[&["inventory_limit"]],
                },
                AdmissionParent {
                    holds: &["inventory_limit"],
                    children: &[&["orders_limit"]],
                },
            ],
            expected_running: 2,
        },
        GroupAdmissionTestCase {
            description: "a group waits while another holds the limit its child needs",
            limits: &[("orders_limit", 2), ("inventory_limit", 1)],
            parents: &[
                AdmissionParent {
                    holds: &["orders_limit"],
                    children: &[&["inventory_limit"]],
                },
                AdmissionParent {
                    holds: &["inventory_limit"],
                    children: &[&["orders_limit"]],
                },
            ],
            expected_running: 1,
        },
        GroupAdmissionTestCase {
            description: "a three-way cycle admits one group at a time",
            limits: &[
                ("orders_limit", 1),
                ("inventory_limit", 1),
                ("products_limit", 1),
            ],
            parents: &[
                AdmissionParent {
                    holds: &["orders_limit"],
                    children: &[&["inventory_limit"]],
                },
                AdmissionParent {
                    holds: &["inventory_limit"],
                    children: &[&["products_limit"]],
                },
                AdmissionParent {
                    holds: &["products_limit"],
                    children: &[&["orders_limit"]],
                },
            ],
            expected_running: 1,
        },
        GroupAdmissionTestCase {
            description: "a later stage's limit is taken before the first stage runs",
            limits: &[("orders_limit", 1), ("inventory_limit", 1)],
            parents: &[
                AdmissionParent {
                    holds: &["orders_limit"],
                    children: &[&[], &["inventory_limit"]],
                },
                AdmissionParent {
                    holds: &["inventory_limit"],
                    children: &[&[], &["orders_limit"]],
                },
            ],
            expected_running: 1,
        },
        GroupAdmissionTestCase {
            description: "a group holding every child limit excludes its peer until it finishes",
            limits: &[
                ("orders_limit", 1),
                ("inventory_limit", 1),
                ("products_limit", 1),
            ],
            parents: &[
                AdmissionParent {
                    holds: &["orders_limit"],
                    children: &[&["inventory_limit", "products_limit"]],
                },
                AdmissionParent {
                    holds: &["inventory_limit"],
                    children: &[&["products_limit"]],
                },
            ],
            expected_running: 1,
        },
        GroupAdmissionTestCase {
            description: "a group's child limits are taken with its own limits",
            limits: &[
                ("orders_limit", 1),
                ("inventory_limit", 1),
                ("products_limit", 1),
                ("support_limit", 1),
            ],
            parents: &[
                AdmissionParent {
                    holds: &["orders_limit", "products_limit"],
                    children: &[&["inventory_limit"]],
                },
                AdmissionParent {
                    holds: &["inventory_limit"],
                    children: &[&["orders_limit", "products_limit"]],
                },
                AdmissionParent {
                    holds: &["support_limit"],
                    children: &[&["orders_limit"]],
                },
            ],
            expected_running: 1,
        },
    ];
    for test_case in test_cases {
        for backend in [Backend::Sqlite, Backend::Postgres] {
            run(async {
                let Some(fixture) = open_test_store(backend).await else {
                    return;
                };
                let store = &fixture.store;
                migrate_store(store).await.expect("migrate");
                let replica = second_store(store).await;
                let location = create_location(store, "orders", "test-admin")
                    .await
                    .expect("location");
                let actor = AuditContext {
                    actor: "test-operator".into(),
                    granting_role: "control-store-owner".into(),
                    request_id: Uuid::now_v7(),
                    ip_address: None,
                };
                let mut input = snapshot(location);
                let mut jobs = serde_json::Map::new();
                let mut groups = serde_json::Map::new();
                let mut child_count = 0;
                for (index, parent) in test_case.parents.iter().enumerate() {
                    let mut members = serde_json::Map::new();
                    let mut selection = BTreeSet::new();
                    let mut earlier_nodes: Vec<&str> = Vec::new();
                    for (stage, needs) in parent.children.iter().enumerate() {
                        let name = format!("orders_job_{index}_{stage}");
                        let node =
                            ["orders", "customers", "inventory", "products"][child_count % 4];
                        child_count += 1;
                        selection.insert(node);
                        // Each stage reads every earlier stage's node, so lineage orders the stages.
                        input.nodes.get_mut(node).expect("stage node").definition["deps"] =
                            json!(earlier_nodes);
                        earlier_nodes.push(node);
                        jobs.insert(name.clone(), json!({"description": "Build a synthetic stage", "selection": [node], "job_concurrency_limits": one_slot_each(needs)}));
                        let after: Vec<String> = (0..stage)
                            .map(|earlier| format!("orders_job_{index}_{earlier}"))
                            .collect();
                        members.insert(name, json!(after));
                    }
                    groups.insert(format!("orders_group_{index}"), json!({"description": "Complete a synthetic group", "selection": selection, "job_concurrency_limits": one_slot_each(parent.holds), "jobs": members}));
                }
                input.documents.insert("jobs".into(), json!(jobs));
                input.documents.insert("groups".into(), json!(groups));
                publish_snapshot(store, &input)
                    .await
                    .expect("publish groups");
                let lease = acquire_lease(store, (Uuid::now_v7(), None))
                    .await
                    .expect("elect")
                    .expect("leader");
                let limits: BTreeMap<String, NonZeroU32> = test_case
                    .limits
                    .iter()
                    .map(|(key, count)| {
                        (
                            (*key).into(),
                            NonZeroU32::new(*count).expect("positive capacity"),
                        )
                    })
                    .collect();
                let scope = (location, "development");
                for index in 0..test_case.parents.len() {
                    request_job_run(
                        store,
                        (&actor, None),
                        &JobRunRequest {
                            // Higher-priority arrivals contend with groups that already hold their limits.
                            run_id: Uuid::from_u128(1000 - index as u128),
                            location_id: location,
                            target: "development".into(),
                            job_key: format!("orders_group_{index}"),
                            reason: "Exercise capacity-aware admission".into(),
                            priority: index as i64 + 1,
                            window: None,
                            full_refresh: false,
                            select: Vec::new(),
                            exclude: Vec::new(),
                        },
                    )
                    .await
                    .expect("request group");
                    let (first, second) = tokio::join!(
                        advance_groups::<SqlRunHost>(store, &lease, (&limits, scope)),
                        advance_groups::<SqlRunHost>(&replica, &lease, (&limits, scope))
                    );
                    first.expect("first scheduler admits higher-priority arrival");
                    second.expect("replica admits only within limits");
                }
                for _ in 0..test_case.parents.len() {
                    let (first, second) = tokio::join!(
                        advance_groups::<SqlRunHost>(store, &lease, (&limits, scope)),
                        advance_groups::<SqlRunHost>(&replica, &lease, (&limits, scope))
                    );
                    first.expect("first scheduler advance");
                    second.expect("second scheduler advance");
                }
                let initial = list_runs(store, scope, 100)
                    .await
                    .expect("initial runs")
                    .runs;
                assert_eq!(
                    initial
                        .iter()
                        .filter(|run| run.status == RunStatus::Running)
                        .count(),
                    test_case.expected_running,
                    "{} {backend:?}",
                    test_case.description
                );
                for iteration in 0..child_count {
                    let owner = [store, &replica][iteration % 2];
                    for _ in 0..test_case.parents.len() {
                        advance_groups::<SqlRunHost>(owner, &lease, (&limits, scope))
                            .await
                            .expect("resume group from durable state");
                    }
                    let claim = claim_next_run::<SqlRunHost>(owner, &lease, &limits, Some(scope))
                        .await
                        .expect("claim")
                        .expect(test_case.description);
                    // Re-evaluate while a physical child still holds its temporary claims.
                    advance_groups::<SqlRunHost>(&replica, &lease, (&limits, scope))
                        .await
                        .expect("advance during running claim");
                    let occupied = slot_counts(store).await;
                    assert!(
                        occupied
                            .iter()
                            .all(|(key, count)| *count <= i64::from(limits[key].get())),
                        "{} {occupied:?}",
                        test_case.description
                    );
                    succeed(owner, &claim).await;
                }
                advance_groups::<SqlRunHost>(store, &lease, (&limits, scope))
                    .await
                    .expect("aggregate final children");
                let finished = list_runs(&replica, scope, 100)
                    .await
                    .expect("finished groups")
                    .runs;
                assert_eq!(finished.len(), test_case.parents.len() + child_count);
                assert!(
                    finished.iter().all(|run| run.status == RunStatus::Success),
                    "{} {finished:?}",
                    test_case.description
                );
                assert!(
                    slot_counts(store).await.is_empty(),
                    "terminal parents release their own slots"
                );
                close_store(replica).await;
                close_test_store(fixture).await;
            });
        }
    }
}

#[test]
fn given_an_older_blocked_allow_group_when_an_independent_generation_is_queued_then_overlap_allow_still_runs()
 {
    let test_cases = [
        RunLifecycleTestCase {
            description: "SQLite preserves overlap allow across generations",
            backend: Backend::Sqlite,
            expected_status: RunStatus::Running,
        },
        RunLifecycleTestCase {
            description: "PostgreSQL preserves overlap allow across generations",
            backend: Backend::Postgres,
            expected_status: RunStatus::Running,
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
            let actor = AuditContext {
                actor: "test-operator".into(),
                granting_role: "control-store-owner".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            let mut input = snapshot(location);
            input.documents.insert(
                "jobs".into(),
                json!({"stage": {"description": "Build a pinned stage", "selection": ["orders"]}}),
            );
            input.documents.insert("groups".into(), json!({"daily": {"description": "Allow independent generations", "selection": ["orders"], "job_concurrency_limits": {"orders_limit": {"amount": 1, "limit": 100}}, "jobs": {"stage": []}}}));
            let first = publish_snapshot(store, &input)
                .await
                .expect("first snapshot");
            let older = JobRunRequest {
                run_id: Uuid::from_u128(2000),
                location_id: location,
                target: "development".into(),
                job_key: "daily".into(),
                reason: "Older group".into(),
                priority: 1,
                window: None,
                full_refresh: false,
                select: Vec::new(),
                exclude: Vec::new(),
            };
            request_job_run(store, (&actor, None), &older)
                .await
                .expect("older request");
            input.generation = 2;
            input.documents.get_mut("jobs").expect("jobs")["stage"]["selection"] =
                json!(["inventory"]);
            input.documents.get_mut("groups").expect("groups")["daily"]["selection"] =
                json!(["inventory"]);
            input.documents.get_mut("groups").expect("groups")["daily"]["job_concurrency_limits"] =
                one_slot_each(&["inventory_limit"]);
            publish_snapshot(store, &input)
                .await
                .expect("second snapshot");
            let newer = JobRunRequest {
                run_id: Uuid::from_u128(1000),
                reason: "Independent replacement generation".into(),
                ..older.clone()
            };
            request_job_run(store, (&actor, None), &newer)
                .await
                .expect("newer request");
            let mut physical = request((location, first.snapshot_id), 3000, 10, &["products"]);
            physical
                .job_concurrency_limits
                .insert("orders_limit".into(), job_concurrency_slots(1, 100));
            queue(store, &physical).await;
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let limits = BTreeMap::from([
                ("orders_limit".into(), NonZeroU32::new(1).expect("one")),
                ("inventory_limit".into(), NonZeroU32::new(1).expect("one")),
            ]);
            let scope = (location, "development");
            let blocker = claim_next_run::<SqlRunHost>(store, &lease, &limits, Some(scope))
                .await
                .expect("physical claim")
                .expect("higher priority blocker");
            assert_eq!(blocker.request.run_id, physical.run_id);
            advance_groups::<SqlRunHost>(store, &lease, (&limits, scope))
                .await
                .expect("independent group admission");
            let runs = list_runs(store, scope, 100).await.expect("runs").runs;
            assert_eq!(
                runs.iter()
                    .find(|run| run.run_id == older.run_id)
                    .expect("older")
                    .status,
                RunStatus::Queued
            );
            assert_eq!(
                runs.iter()
                    .find(|run| run.run_id == newer.run_id)
                    .expect("newer")
                    .status,
                test_case.expected_status,
                "{}",
                test_case.description
            );
            let child = claim_next_run::<SqlRunHost>(store, &lease, &limits, Some(scope))
                .await
                .expect("new child")
                .expect("allow generation can progress");
            assert_eq!(child.request.parent_run_id, Some(newer.run_id));
            assert_eq!(child.request.selection, ["inventory".to_owned()].into());
            succeed(store, &child).await;
            advance_groups::<SqlRunHost>(store, &lease, (&limits, scope))
                .await
                .expect("finish replacement parent");
            succeed(store, &blocker).await;
            advance_groups::<SqlRunHost>(store, &lease, (&limits, scope))
                .await
                .expect("old parent retries after blocker drains");
            let child = claim_next_run::<SqlRunHost>(store, &lease, &limits, Some(scope))
                .await
                .expect("old child")
                .expect("older group makes progress");
            assert_eq!(child.request.parent_run_id, Some(older.run_id));
            succeed(store, &child).await;
            advance_groups::<SqlRunHost>(store, &lease, (&limits, scope))
                .await
                .expect("complete all groups");
            assert!(
                list_runs(store, scope, 100)
                    .await
                    .expect("finished")
                    .runs
                    .iter()
                    .all(|run| run.status == RunStatus::Success)
            );
            assert!(slot_counts(store).await.is_empty());
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_large_healthy_project_with_blocked_groups_when_claiming_then_unrelated_work_has_a_bounded_write_lock()
 {
    let test_cases = [
        GroupQueueTestCase {
            description: "SQLite scans a full blocked group page without expanding unrelated bodies",
            backend: Backend::Sqlite,
            group_count: 105,
            node_count: 3000,
            expected_max_claim_millis: 2000,
            expected_max_claim_statements: 50,
        },
        GroupQueueTestCase {
            description: "PostgreSQL scans a full blocked group page without expanding unrelated bodies",
            backend: Backend::Postgres,
            group_count: 105,
            node_count: 3000,
            expected_max_claim_millis: 2000,
            expected_max_claim_statements: 50,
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
            let actor = AuditContext {
                actor: "test-operator".into(),
                granting_role: "control-store-owner".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            let mut input = snapshot(location);
            let template = input.nodes["orders"].clone();
            for index in 0..test_case.node_count {
                let mut node = template.clone();
                node.definition["description"] =
                    json!(format!("Orders {index} {}", "details ".repeat(128)));
                input.nodes.insert(format!("orders_{index}"), node);
            }
            let jobs = (0..test_case.group_count).map(|index| (format!("job_{index}"), json!({"description": "Build orders", "selection": ["orders"], "job_concurrency_limits": {"warehouse": {"amount": 1, "limit": 100}}}))).collect::<serde_json::Map<_, _>>();
            let groups = (0..test_case.group_count).map(|index| (format!("group_{index}"), json!({"description": "Independent order group", "selection": ["orders"], "jobs": {format!("job_{index}"): []}}))).collect::<serde_json::Map<_, _>>();
            input.documents.insert("jobs".into(), json!(jobs));
            input.documents.insert("groups".into(), json!(groups));
            input.documents.insert(
                "columns".into(),
                json!({"orders": "unused display metadata ".repeat(100000)}),
            );
            let (published, (statements, _)) =
                costliest_writer_turn(publish_snapshot(store, &input)).await;
            let published = published.expect("publish large project");
            assert!(statements <= 50, "publishing took {statements} statements");
            let elected = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let lease = extend_lease_through_test(store, elected).await;
            let limits = BTreeMap::from([("warehouse".into(), NonZeroU32::new(1).expect("one"))]);
            let scope = (location, "development");
            let mut physical = request((location, published.snapshot_id), 1, 10, &["products"]);
            physical
                .job_concurrency_limits
                .insert("warehouse".into(), job_concurrency_slots(1, 100));
            queue(store, &physical).await;
            let blocker = claim_next_run::<SqlRunHost>(store, &lease, &limits, Some(scope))
                .await
                .expect("claim")
                .expect("blocker");
            for index in 0..test_case.group_count {
                request_job_run(
                    store,
                    (&actor, None),
                    &JobRunRequest {
                        run_id: Uuid::from_u128(1000 + index as u128),
                        location_id: location,
                        target: "development".into(),
                        job_key: format!("group_{index}"),
                        reason: "Exercise blocked group queue".into(),
                        priority: 1,
                        window: None,
                        full_refresh: false,
                        select: Vec::new(),
                        exclude: Vec::new(),
                    },
                )
                .await
                .expect("request group");
            }
            let started = std::time::Instant::now();
            advance_groups::<SqlRunHost>(store, &lease, (&limits, scope))
                .await
                .expect("admit independent parents");
            eprintln!(
                "{:?}: {} parent admissions in {:?}",
                test_case.backend,
                test_case.group_count,
                started.elapsed()
            );
            let unrelated = request((location, published.snapshot_id), 2, -1, &["customers"]);
            queue(store, &unrelated).await;
            let started = std::time::Instant::now();
            let (claim, (statements, _)) = costliest_writer_turn(claim_next_run::<SqlRunHost>(
                store,
                &lease,
                &limits,
                Some(scope),
            ))
            .await;
            let claim = claim
                .expect("scan blocked children")
                .expect("unrelated work");
            let elapsed = started.elapsed();
            eprintln!(
                "{:?}: {} groups / {} nodes, claim transaction {:?}, {statements} statements",
                test_case.backend, test_case.group_count, test_case.node_count, elapsed
            );
            assert_eq!(
                claim.request.run_id, unrelated.run_id,
                "{}",
                test_case.description
            );
            assert!(
                elapsed.as_millis() <= test_case.expected_max_claim_millis
                    && statements <= test_case.expected_max_claim_statements,
                "{}: {elapsed:?}, {statements} statements",
                test_case.description
            );
            succeed(store, &claim).await;
            let parent = Uuid::from_u128(1000);
            cancel_run(store, Uuid::new_v5(&parent, b"job_0")).await;
            tokio::time::timeout(
                std::time::Duration::from_secs(30),
                advance_groups::<SqlRunHost>(store, &lease, (&limits, scope)),
            )
            .await
            .expect("a settled parent cannot spin while its job concurrency limit is occupied")
            .expect("advance after member cancellation");
            assert!(
                list_runs(store, scope, 500)
                    .await
                    .expect("runs")
                    .runs
                    .iter()
                    .any(|run| run.run_id == parent && run.status.is_terminal())
            );
            succeed(store, &blocker).await;
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_group_on_a_local_database_file_when_claiming_then_its_members_take_the_file_in_turn_and_another_target_waits()
 {
    let test_cases = [
        GroupDatabaseFileTestCase {
            description: "SQLite group members share the database file in turn",
            backend: Backend::Sqlite,
            expected_claimed_together: 1,
            expected_jobs: BTreeSet::from(["load_customers", "load_inventory"]),
        },
        GroupDatabaseFileTestCase {
            description: "PostgreSQL group members share the database file in turn",
            backend: Backend::Postgres,
            expected_claimed_together: 1,
            expected_jobs: BTreeSet::from(["load_customers", "load_inventory"]),
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let actor = AuditContext {
                actor: "test-operator".into(),
                granting_role: "control-store-owner".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            let location = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(
                "../../benchmarks/duckshop/edge_cases/orchestration/group_database_file.json",
            );
            let case: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(path).expect("DuckShop group"))
                    .expect("group case");
            let mut input = snapshot(location);
            for kind in ["jobs", "groups", "connection"] {
                input.documents.insert(kind.into(), case[kind].clone());
            }
            publish_snapshot(store, &input).await.expect("publish");
            let mut staging = snapshot(location);
            staging.target = "staging".into();
            staging
                .documents
                .insert("connection".into(), case["connection"].clone());
            let staging = publish_snapshot(store, &staging)
                .await
                .expect("publish staging");
            request_job_run(
                store,
                (&actor, None),
                &JobRunRequest {
                    run_id: Uuid::now_v7(),
                    location_id: location,
                    target: "development".into(),
                    job_key: "daily".into(),
                    reason: "Load the warehouse file once".into(),
                    priority: 1,
                    window: None,
                    full_refresh: false,
                    select: Vec::new(),
                    exclude: Vec::new(),
                },
            )
            .await
            .expect("queue group");
            let mut other = request((location, staging.snapshot_id), 9, 0, &["orders"]);
            other.target = "staging".into();
            queue(store, &other).await;
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let limits = BTreeMap::new();
            advance_groups::<SqlRunHost>(
                store,
                &lease,
                (&limits, RunDispatch::from(Some((location, "development")))),
            )
            .await
            .expect("admit group");
            let mut first = Vec::new();
            for _ in 0..3 {
                first.extend(
                    claim_next_run::<SqlRunHost>(store, &lease, &limits, None)
                        .await
                        .expect("claim"),
                );
            }
            assert_eq!(
                first.len(),
                test_case.expected_claimed_together,
                "{}: one member opens the file, and the other target waits",
                test_case.description
            );
            assert_eq!(
                slot_counts(store).await,
                BTreeMap::from([("warehouse.duckdb".to_owned(), 1)])
            );
            succeed(store, &first[0]).await;
            first.extend(
                claim_next_run::<SqlRunHost>(store, &lease, &limits, None)
                    .await
                    .expect("claim after finish"),
            );
            assert_eq!(
                first
                    .iter()
                    .map(|claim| claim.request.job_key.as_deref().unwrap_or_default())
                    .collect::<BTreeSet<_>>(),
                test_case.expected_jobs,
                "{}: the other member runs once the file is free",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
