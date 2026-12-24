//! A group's `[dependencies] on_failure` decides what each member does after a job it depends on fails.

use crate::authorization::models::Action;
use crate::runs::models::SqlRunHost;
use dagnet_server::runs::main::execution::advance_groups::advance_groups;
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use std::collections::BTreeMap;

use chrono::{TimeDelta, Utc};
use serde_json::json;
use uuid::Uuid;

use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::main::execution::run_execution::run_execution;
use crate::runs::main::{
    listings::list_runs::list_runs, requests::request_job_run::request_job_run,
};
use crate::runs::models::JobRunRequest;
use crate::runs::models::RunChange;
use crate::runs::tests::claim_helpers::{
    finish, member_reactions, publish_dependency_group, publish_group_setting,
    queue_start_by_group, rerun_start_by_member,
};
use crate::runs::tests::helpers::core_decision;
use crate::runs::tests::retry_helpers::{
    claim_ready, report, run_record, start_group_case, view_only,
};
use crate::runs::tests::test_types::{ChainNode, SkipRootsTestCase, StartByTestCase};
use crate::runs::tests::test_types::{
    GroupDependencyTestCase, MemberReaction, MemberRetryScopeTestCase,
};
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::group_outcomes::models::HeldBackKind;
use dagnet_server::groups::models::RunStatus;
use dagnet_server::lost_runs::models::StaleClaimTimeout;
use dagnet_server::runs::main::execution::intended_roots::intended_roots;
use dagnet_server::runs::main::execution::run_verdict::run_verdict;
use dagnet_server::runs::main::person::read_person_run_events::read_person_run_events;
use dagnet_server::runs::models::RunOutcome;
use dagnet_server::runs::models::{NodeOutcome, RunOrigin};

const SKIPPED_CHAIN: &[ChainNode] = &[
    (
        "customers",
        NodeOutcome::Skipped,
        None,
        Some("production only"),
    ),
    ("inventory", NodeOutcome::Skipped, Some("customers"), None),
    ("products", NodeOutcome::Skipped, Some("customers"), None),
];
const NOT_RUN_CHAIN: &[ChainNode] = &[
    ("customers", NodeOutcome::NotRun, None, None),
    ("inventory", NodeOutcome::Skipped, Some("customers"), None),
    ("products", NodeOutcome::Skipped, Some("customers"), None),
];
const BUILT_CHAIN: &[ChainNode] = &[
    (
        "customers",
        NodeOutcome::Skipped,
        None,
        Some("production only"),
    ),
    ("inventory", NodeOutcome::Success, None, None),
    ("products", NodeOutcome::Success, None, None),
];
const SHORT_CHAIN: &[ChainNode] = &[
    (
        "customers",
        NodeOutcome::Skipped,
        None,
        Some("production only"),
    ),
    ("inventory", NodeOutcome::Skipped, Some("customers"), None),
];

#[test]
fn given_a_failed_member_when_its_dependents_react_then_each_dependency_policy_and_override_applies()
 {
    let test_cases = [
        GroupDependencyTestCase {
            description: "SQLite: partial by default skips only downstream nodes",
            backend: Backend::Sqlite,
            dependency_failure: json!({}),
            failed_config: json!({}),
            expected_marts: MemberReaction::Runs(vec![("orders", "customers")]),
            expected_inventory: MemberReaction::Runs(vec![("inventory", "customers")]),
        },
        GroupDependencyTestCase {
            description: "SQLite: skip ends dependents without running them",
            backend: Backend::Sqlite,
            dependency_failure: json!({"marts_job": "skip", "inventory_job": "skip"}),
            failed_config: json!({}),
            expected_marts: MemberReaction::Skipped,
            expected_inventory: MemberReaction::Skipped,
        },
        GroupDependencyTestCase {
            description: "SQLite: run builds every node regardless",
            backend: Backend::Sqlite,
            dependency_failure: json!({"marts_job": "run", "inventory_job": "run"}),
            failed_config: json!({}),
            expected_marts: MemberReaction::Runs(Vec::new()),
            expected_inventory: MemberReaction::Runs(Vec::new()),
        },
        GroupDependencyTestCase {
            description: "SQLite: a member override differs from the group default",
            backend: Backend::Sqlite,
            dependency_failure: json!({"inventory_job": "skip"}),
            failed_config: json!({}),
            expected_marts: MemberReaction::Runs(vec![("orders", "customers")]),
            expected_inventory: MemberReaction::Skipped,
        },
        GroupDependencyTestCase {
            description: "SQLite: a failed critical node stops nothing beyond its own dependency policy",
            backend: Backend::Sqlite,
            dependency_failure: json!({}),
            failed_config: json!({"critical": true}),
            expected_marts: MemberReaction::Runs(vec![("orders", "customers")]),
            expected_inventory: MemberReaction::Runs(vec![("inventory", "customers")]),
        },
        GroupDependencyTestCase {
            description: "PostgreSQL: partial by default skips only downstream nodes",
            backend: Backend::Postgres,
            dependency_failure: json!({}),
            failed_config: json!({}),
            expected_marts: MemberReaction::Runs(vec![("orders", "customers")]),
            expected_inventory: MemberReaction::Runs(vec![("inventory", "customers")]),
        },
        GroupDependencyTestCase {
            description: "PostgreSQL: skip ends dependents without running them",
            backend: Backend::Postgres,
            dependency_failure: json!({"marts_job": "skip", "inventory_job": "skip"}),
            failed_config: json!({}),
            expected_marts: MemberReaction::Skipped,
            expected_inventory: MemberReaction::Skipped,
        },
        GroupDependencyTestCase {
            description: "PostgreSQL: run builds every node regardless",
            backend: Backend::Postgres,
            dependency_failure: json!({"marts_job": "run", "inventory_job": "run"}),
            failed_config: json!({}),
            expected_marts: MemberReaction::Runs(Vec::new()),
            expected_inventory: MemberReaction::Runs(Vec::new()),
        },
        GroupDependencyTestCase {
            description: "PostgreSQL: a member override differs from the group default",
            backend: Backend::Postgres,
            dependency_failure: json!({"inventory_job": "skip"}),
            failed_config: json!({}),
            expected_marts: MemberReaction::Runs(vec![("orders", "customers")]),
            expected_inventory: MemberReaction::Skipped,
        },
        GroupDependencyTestCase {
            description: "PostgreSQL: a failed critical node stops nothing beyond its own dependency policy",
            backend: Backend::Postgres,
            dependency_failure: json!({}),
            failed_config: json!({"critical": true}),
            expected_marts: MemberReaction::Runs(vec![("orders", "customers")]),
            expected_inventory: MemberReaction::Runs(vec![("inventory", "customers")]),
        },
    ];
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
            publish_dependency_group(
                store,
                location,
                (&test_case.dependency_failure, &test_case.failed_config),
            )
            .await;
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
            let staging = claim_next_run::<SqlRunHost>(store, &lease, &limits, Some(scope))
                .await
                .expect("claim staging")
                .expect("staging ready");
            assert_eq!(
                staging.request.job_key.as_deref(),
                Some("staging_job"),
                "{}",
                test_case.description
            );
            assert!(
                claim_next_run::<SqlRunHost>(store, &lease, &limits, Some(scope))
                    .await
                    .expect("dependents wait")
                    .is_none(),
                "{}: dependents wait for the job they read from",
                test_case.description
            );
            finish(store, &staging, (NodeOutcome::Failed, RunOutcome::Failed)).await;
            advance_groups::<SqlRunHost>(store, &lease, (&limits, scope))
                .await
                .expect("react to the failure");
            let reactions: BTreeMap<String, MemberReaction> =
                member_reactions(store, &lease, (&limits, scope)).await;
            assert_eq!(
                (&reactions["marts_job"], &reactions["inventory_job"]),
                (&test_case.expected_marts, &test_case.expected_inventory),
                "{}",
                test_case.description
            );
            for _ in 0..2 {
                advance_groups::<SqlRunHost>(store, &lease, (&limits, scope))
                    .await
                    .expect("finish group");
            }
            let runs = list_runs(store, scope, 100).await.expect("runs").runs;
            let parent = runs
                .iter()
                .find(|record| record.run_id == group)
                .expect("group");
            assert!(
                parent.status == RunStatus::Failed,
                "{}: {:?}",
                test_case.description,
                parent.status
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_nodes_another_member_skipped_on_purpose_or_failed_when_a_member_reads_them_then_it_skips_naming_the_root_and_only_a_failure_blocks_it()
 {
    let test_cases = [
        SkipRootsTestCase {
            description: "SQLite: a skip made on purpose two nodes upstream, recorded at its root as one build records it",
            backend: Backend::Sqlite,
            case: "member_skip_chain.json",
            chain: (SKIPPED_CHAIN, RunOutcome::Success),
            expected_skipped: &[("orders", "customers")],
            expected_intended: &["customers"],
            expected_held_back: Some((
                "chain_job",
                HeldBackKind::Skipped,
                &["customers", "inventory", "products", "orders"],
            )),
            expected_orders: RunStatus::Success,
        },
        SkipRootsTestCase {
            description: "PostgreSQL: a skip made on purpose two nodes upstream, recorded at its root as one build records it",
            backend: Backend::Postgres,
            case: "member_skip_chain.json",
            chain: (SKIPPED_CHAIN, RunOutcome::Success),
            expected_skipped: &[("orders", "customers")],
            expected_intended: &["customers"],
            expected_held_back: Some((
                "chain_job",
                HeldBackKind::Skipped,
                &["customers", "inventory", "products", "orders"],
            )),
            expected_orders: RunStatus::Success,
        },
        SkipRootsTestCase {
            description: "SQLite: a root left not run by a member that failed",
            backend: Backend::Sqlite,
            case: "member_skip_chain.json",
            chain: (NOT_RUN_CHAIN, RunOutcome::Failed),
            expected_skipped: &[("orders", "customers")],
            expected_intended: &[],
            expected_held_back: Some((
                "chain_job",
                HeldBackKind::Failure,
                &["customers", "inventory", "products", "orders"],
            )),
            expected_orders: RunStatus::Blocked,
        },
        SkipRootsTestCase {
            description: "PostgreSQL: a root left not run by a member that failed",
            backend: Backend::Postgres,
            case: "member_skip_chain.json",
            chain: (NOT_RUN_CHAIN, RunOutcome::Failed),
            expected_skipped: &[("orders", "customers")],
            expected_intended: &[],
            expected_held_back: Some((
                "chain_job",
                HeldBackKind::Failure,
                &["customers", "inventory", "products", "orders"],
            )),
            expected_orders: RunStatus::Blocked,
        },
        SkipRootsTestCase {
            description: "SQLite: nodes another member built stop a skip made on purpose, as in one build",
            backend: Backend::Sqlite,
            case: "member_skip_chain.json",
            chain: (BUILT_CHAIN, RunOutcome::Success),
            expected_skipped: &[],
            expected_intended: &["customers"],
            expected_held_back: None,
            expected_orders: RunStatus::Success,
        },
        SkipRootsTestCase {
            description: "PostgreSQL: nodes another member built stop a skip made on purpose, as in one build",
            backend: Backend::Postgres,
            case: "member_skip_chain.json",
            chain: (BUILT_CHAIN, RunOutcome::Success),
            expected_skipped: &[],
            expected_intended: &["customers"],
            expected_held_back: None,
            expected_orders: RunStatus::Success,
        },
        SkipRootsTestCase {
            description: "SQLite: a failure beside a skip made on purpose wins",
            backend: Backend::Sqlite,
            case: "member_skip_beside_failure.json",
            chain: (SHORT_CHAIN, RunOutcome::Success),
            expected_skipped: &[("orders", "products")],
            expected_intended: &["customers"],
            expected_held_back: Some((
                "products_job",
                HeldBackKind::Failure,
                &["products", "orders"],
            )),
            expected_orders: RunStatus::Blocked,
        },
        SkipRootsTestCase {
            description: "PostgreSQL: a failure beside a skip made on purpose wins",
            backend: Backend::Postgres,
            case: "member_skip_beside_failure.json",
            chain: (SHORT_CHAIN, RunOutcome::Success),
            expected_skipped: &[("orders", "products")],
            expected_intended: &["customers"],
            expected_held_back: Some((
                "products_job",
                HeldBackKind::Failure,
                &["products", "orders"],
            )),
            expected_orders: RunStatus::Blocked,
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
            let started = start_group_case(store, (test_case.case, false, view_only())).await;
            let (limits, lease) = (BTreeMap::new(), &started.lease);
            let scope = (started.location_id, "development");
            let mut first = claim_ready(store, &started).await;
            first.insert(
                started.staging.request.job_key.clone().unwrap_or_default(),
                started.staging.clone(),
            );
            let chain = &first["chain_job"];
            report(store, chain, RunChange::Started).await;
            for (node, outcome, cause, message) in test_case.chain.0 {
                let change = RunChange::NodeFinished {
                    node_key: (*node).into(),
                    outcome: *outcome,
                    rows_affected: None,
                    table_rows: None,
                    no_change_reason: None,
                    error_code: None,
                    skipped_because_of: cause.map(str::to_owned),
                    error_message: message.map(str::to_owned),
                    phase: None,
                    action: None,
                    warnings: Vec::new(),
                    soft_skip: false,
                };
                report(store, chain, change).await;
            }
            let ended = RunChange::Finished {
                outcome: test_case.chain.1,
                reason: "worker finished".into(),
                reason_code: None,
                exit_code: Some(0),
                help: None,
            };
            report(store, chain, ended).await;
            for products in first.get("products_job").into_iter() {
                finish(store, products, (NodeOutcome::Failed, RunOutcome::Failed)).await;
            }
            advance_groups::<SqlRunHost>(store, lease, (&limits, scope))
                .await
                .expect("advance once the upstream members end");
            let orders = &claim_ready(store, &started).await["orders_job"];
            let execution = run_execution(
                store,
                (orders.request.run_id, orders.claim_id),
                StaleClaimTimeout::default(),
            )
            .await
            .expect("execution")
            .expect("claimed");
            let (skips, held) = core_decision(store, &execution).await;
            let intended = intended_roots(&execution.upstream_outcomes);
            assert_eq!(
                (skips.clone(), intended.clone()),
                (
                    test_case
                        .expected_skipped
                        .iter()
                        .map(|(node, root)| ((*node).to_owned(), (*root).to_owned()))
                        .collect(),
                    test_case
                        .expected_intended
                        .iter()
                        .map(|root| (*root).to_owned())
                        .collect(),
                ),
                "{}: orders_job's build, told how the upstream nodes ended, skips naming the root, and knows which roots were made on purpose",
                test_case.description
            );
            report(store, orders, RunChange::Started).await;
            for held_back in Some(held).filter(|held| !held.is_empty()).into_iter() {
                report(store, orders, RunChange::NodesHeldBack { held_back }).await;
            }
            let events = read_person_run_events::<Action, SqlRunHost>(
                store,
                (&started.context, started.people.0),
                (
                    (started.location_id, "development", orders.request.run_id),
                    (0, 1000, &[]),
                ),
                DefaultRole::None,
            )
            .await
            .expect("events")
            .expect("run");
            let held_back: Vec<_> = events
                .into_iter()
                .filter_map(|event| event.held_back)
                .flatten()
                .map(|held| {
                    (
                        held.node_key,
                        held.root.node_key,
                        held.root.job_key,
                        held.root.kind,
                        held.chain,
                    )
                })
                .collect();
            let expected_held_back: Vec<_> = test_case
                .expected_held_back
                .iter()
                .zip(test_case.expected_skipped)
                .map(|((job, kind, chain), (node, root))| {
                    (
                        (*node).to_owned(),
                        (*root).to_owned(),
                        Some((*job).to_owned()),
                        *kind,
                        chain
                            .iter()
                            .map(|key| (*key).to_owned())
                            .collect::<Vec<_>>(),
                    )
                })
                .collect();
            assert_eq!(
                held_back, expected_held_back,
                "{}: orders_job's build records what it holds back, from which member, why and through which nodes",
                test_case.description
            );
            let mut facts = BTreeMap::new();
            for node in &orders.request.selection {
                let root = skips.get(node);
                let outcome = root.map_or(NodeOutcome::Success, |_| NodeOutcome::Skipped);
                facts.insert(node.clone(), (outcome, root.cloned()));
                let change = RunChange::NodeFinished {
                    node_key: node.clone(),
                    outcome,
                    rows_affected: None,
                    table_rows: None,
                    no_change_reason: None,
                    error_code: None,
                    skipped_because_of: root.cloned(),
                    error_message: None,
                    phase: None,
                    action: None,
                    warnings: Vec::new(),
                    soft_skip: false,
                };
                report(store, orders, change).await;
            }
            let (outcome, _) = run_verdict(&facts, &intended);
            let finished = RunChange::Finished {
                outcome,
                reason: "worker finished".into(),
                reason_code: None,
                exit_code: Some(0),
                help: None,
            };
            report(store, orders, finished).await;
            assert_eq!(
                run_record(store, &started, orders.request.run_id)
                    .await
                    .status,
                test_case.expected_orders,
                "{}: only a failure upstream blocks orders_job, and the server takes its verdict",
                test_case.description
            );
            completed += 1;
            close_test_store(fixture).await;
        });
    }
    assert_eq!(completed, 8, "both backends run");
}

#[test]
fn given_an_upstream_member_retried_in_part_when_a_member_resumes_then_it_still_learns_how_the_nodes_the_retry_left_out_ended()
 {
    use crate::runs::main::requests::request_member_retry::request_member_retry;
    use crate::runs::tests::retry_helpers::{member_retry, report_member, skipped_because};
    use dagnet_server::runs::models::RetryMemberScope;

    let test_cases = [
        MemberRetryScopeTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            scope: RetryMemberScope::UnfinishedNodes,
            fixture: "member_partial_retry.json",
            outcomes: (NodeOutcome::Failed, NodeOutcome::Success),
            expected_selection: &["products"],
        },
        MemberRetryScopeTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            scope: RetryMemberScope::UnfinishedNodes,
            fixture: "member_partial_retry.json",
            outcomes: (NodeOutcome::Failed, NodeOutcome::Success),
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
            let (limits, scope) = (BTreeMap::new(), (started.location_id, "development"));
            let customers: &[ChainNode] = &[("customers", NodeOutcome::Failed, None, Some("bad"))];
            report_member(store, &started.staging, (customers, RunOutcome::Failed)).await;
            advance_groups::<SqlRunHost>(store, &started.lease, (&limits, scope))
                .await
                .expect("advance");
            let marts: &[ChainNode] = &[
                ("products", NodeOutcome::Failed, None, Some("bad")),
                ("inventory", NodeOutcome::Skipped, Some("customers"), None),
            ];
            let first = claim_ready(store, &started).await;
            report_member(store, &first["marts_job"], (marts, RunOutcome::Failed)).await;
            advance_groups::<SqlRunHost>(store, &started.lease, (&limits, scope))
                .await
                .expect("advance");
            let orders = claim_ready(store, &started).await;
            let running = &orders["orders_job"];
            report(store, running, RunChange::Started).await;
            let retry = member_retry(&started, ("marts_job", test_case.scope));
            let admin = (&started.context, started.people.0);
            assert!(
                request_member_retry(store, admin, &retry)
                    .await
                    .expect("retry")
            );
            report(store, running, skipped_because("orders", "products")).await;
            let ended = RunChange::Finished {
                outcome: RunOutcome::Failed,
                reason: "worker finished".into(),
                reason_code: None,
                exit_code: Some(0),
                help: None,
            };
            report(store, running, ended).await;
            advance_groups::<SqlRunHost>(store, &started.lease, (&limits, scope))
                .await
                .expect("advance");
            let retried = claim_ready(store, &started).await;
            let rebuilt: &[ChainNode] = &[("products", NodeOutcome::Success, None, None)];
            report_member(store, &retried["marts_job"], (rebuilt, RunOutcome::Success)).await;
            advance_groups::<SqlRunHost>(store, &started.lease, (&limits, scope))
                .await
                .expect("advance");
            let resumed = &claim_ready(store, &started).await["orders_job"];
            let execution = run_execution(
                store,
                (resumed.request.run_id, resumed.claim_id),
                StaleClaimTimeout::default(),
            )
            .await
            .expect("execution")
            .expect("claimed");
            let told: Vec<(String, Option<String>)> = execution
                .upstream_outcomes
                .iter()
                .map(|seed| {
                    let root = seed.root.as_ref().map(|root| root.node_key.clone());
                    (seed.node_key.clone(), root)
                })
                .collect();
            assert_eq!(
                (
                    retried["marts_job"]
                        .request
                        .selection
                        .iter()
                        .map(String::as_str)
                        .collect::<Vec<_>>(),
                    told
                ),
                (
                    test_case.expected_selection.to_vec(),
                    vec![
                        ("customers".to_owned(), Some("customers".to_owned())),
                        ("inventory".to_owned(), Some("customers".to_owned())),
                        ("products".to_owned(), None),
                    ]
                ),
                "{}: the retry reran products alone, and orders_job is still told inventory was held back by customers",
                test_case.description
            );
            completed += 1;
            close_test_store(fixture).await;
        });
    }
    assert_eq!(completed, 2, "both backends run");
}

#[test]
fn given_a_member_with_start_by_when_its_upstream_still_runs_at_the_deadline_then_it_starts_anyway_in_scheduled_and_triggered_runs()
 {
    let test_cases = [
        StartByTestCase {
            description: "SQLite: a scheduled run before the deadline waits for the job marts_job reads from",
            backend: Backend::Sqlite,
            origin: RunOrigin::Schedule,
            rerun: None,
            member_rerun: &[],
            due_minutes_ago: 30,
            start_by_minutes_from_now: 30,
            expected_claimed: vec!["staging_job"],
        },
        StartByTestCase {
            description: "SQLite: a scheduled run past the deadline starts marts_job while its upstream runs",
            backend: Backend::Sqlite,
            origin: RunOrigin::Schedule,
            rerun: None,
            member_rerun: &[],
            due_minutes_ago: 90,
            start_by_minutes_from_now: -30,
            expected_claimed: vec!["marts_job", "staging_job"],
        },
        StartByTestCase {
            description: "SQLite: a run a person started past the time still waits",
            backend: Backend::Sqlite,
            origin: RunOrigin::Manual,
            rerun: None,
            member_rerun: &[],
            due_minutes_ago: 90,
            start_by_minutes_from_now: -30,
            expected_claimed: vec!["staging_job"],
        },
        StartByTestCase {
            description: "SQLite: a sensor's run counts from when the sensor asked for it",
            backend: Backend::Sqlite,
            origin: RunOrigin::Sensor,
            rerun: None,
            member_rerun: &[],
            due_minutes_ago: 90,
            start_by_minutes_from_now: -30,
            expected_claimed: vec!["marts_job", "staging_job"],
        },
        StartByTestCase {
            description: "SQLite: an automatic retry keeps the deadline of the scheduled run it retries",
            backend: Backend::Sqlite,
            origin: RunOrigin::Schedule,
            rerun: Some(true),
            member_rerun: &[],
            due_minutes_ago: 90,
            start_by_minutes_from_now: -30,
            expected_claimed: vec!["marts_job", "staging_job"],
        },
        StartByTestCase {
            description: "SQLite: a person's rerun of a scheduled run waits",
            backend: Backend::Sqlite,
            origin: RunOrigin::Schedule,
            rerun: Some(false),
            member_rerun: &[],
            due_minutes_ago: 90,
            start_by_minutes_from_now: -30,
            expected_claimed: vec!["staging_job"],
        },
        StartByTestCase {
            description: "PostgreSQL: a scheduled run past the deadline starts marts_job while its upstream runs",
            backend: Backend::Postgres,
            origin: RunOrigin::Schedule,
            rerun: None,
            member_rerun: &[],
            due_minutes_ago: 90,
            start_by_minutes_from_now: -30,
            expected_claimed: vec!["marts_job", "staging_job"],
        },
        StartByTestCase {
            description: "PostgreSQL: an automatic retry keeps the deadline of the scheduled run it retries",
            backend: Backend::Postgres,
            origin: RunOrigin::Schedule,
            rerun: Some(true),
            member_rerun: &[],
            due_minutes_ago: 90,
            start_by_minutes_from_now: -30,
            expected_claimed: vec!["marts_job", "staging_job"],
        },
        StartByTestCase {
            description: "SQLite: a person's retry of marts_job inside a scheduled run waits",
            backend: Backend::Sqlite,
            origin: RunOrigin::Schedule,
            rerun: None,
            member_rerun: &[false],
            due_minutes_ago: 90,
            start_by_minutes_from_now: -30,
            expected_claimed: vec!["staging_job"],
        },
        StartByTestCase {
            description: "SQLite: an automatic retry of marts_job inside a scheduled run keeps the deadline",
            backend: Backend::Sqlite,
            origin: RunOrigin::Schedule,
            rerun: None,
            member_rerun: &[true],
            due_minutes_ago: 90,
            start_by_minutes_from_now: -30,
            expected_claimed: vec!["marts_job", "staging_job"],
        },
        StartByTestCase {
            description: "SQLite: an automatic retry of a person's retry of marts_job still waits",
            backend: Backend::Sqlite,
            origin: RunOrigin::Schedule,
            rerun: None,
            member_rerun: &[false, true],
            due_minutes_ago: 90,
            start_by_minutes_from_now: -30,
            expected_claimed: vec!["staging_job"],
        },
        StartByTestCase {
            description: "PostgreSQL: an automatic retry of a person's retry of marts_job still waits",
            backend: Backend::Postgres,
            origin: RunOrigin::Schedule,
            rerun: None,
            member_rerun: &[false, true],
            due_minutes_ago: 90,
            start_by_minutes_from_now: -30,
            expected_claimed: vec!["staging_job"],
        },
    ];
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
            let start_by = (Utc::now() + TimeDelta::minutes(test_case.start_by_minutes_from_now))
                .format("%H:%M")
                .to_string();
            publish_group_setting(
                store,
                location,
                (
                    "start_by",
                    "marts_job",
                    &json!({"time": start_by, "timezone": "UTC"}),
                ),
            )
            .await
            .expect("publish");
            let group = queue_start_by_group(
                store,
                location,
                (test_case.origin, test_case.due_minutes_ago, test_case.rerun),
            )
            .await;
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let limits = BTreeMap::new();
            let scope = (location, "development");
            advance_groups::<SqlRunHost>(store, &lease, (&limits, scope))
                .await
                .expect("start group");
            rerun_start_by_member(store, group, test_case.member_rerun).await;
            let mut claimed: Vec<String> = Vec::new();
            for _ in 0..3 {
                let Some(claim) = claim_next_run::<SqlRunHost>(store, &lease, &limits, Some(scope))
                    .await
                    .expect("claim a member")
                else {
                    break;
                };
                assert_eq!(
                    claim.request.parent_run_id,
                    Some(group),
                    "{}: only the group run under test has members to claim",
                    test_case.description
                );
                claimed.extend(claim.request.job_key.clone());
            }
            claimed.sort();
            assert_eq!(
                claimed, test_case.expected_claimed,
                "{}: inventory_job, without start_by, always waits",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
