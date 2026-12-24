//! A group run that ends failed names each root failure on its `run_failed` event, with the jobs and nodes it held back.

use crate::runs::models::SqlRunHost;
use dagnet_server::runs::main::execution::advance_groups::advance_groups;
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use std::collections::BTreeMap;

use uuid::Uuid;

use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::main::requests::request_job_run::request_job_run;
use crate::runs::models::JobRunRequest;
use crate::runs::tests::claim_helpers::finish;
use crate::runs::tests::helpers::{group_snapshot, json_column, rows};
use crate::runs::tests::test_types::GroupRootFailureTestCase;
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::group_outcomes::models::JobGroupRootFailure;
use dagnet_server::runs::main::groups::root_failures::root_failures;
use dagnet_server::runs::models::NodeOutcome;
use dagnet_server::runs::models::RunOutcome;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{Parameter, TransactionMode};

const CHAIN: &[(&str, &str, &[&str])] = &[
    ("staging_job", "customers", &[]),
    ("marts_job", "orders", &["staging_job"]),
    ("inventory_job", "inventory", &["marts_job"]),
];
/// Two members build `customers`; the second fails it.
const SHARED: &[(&str, &str, &[&str])] = &[
    ("staging_job", "customers", &[]),
    ("restage_job", "customers", &[]),
    ("marts_job", "orders", &["restage_job", "staging_job"]),
];
const TWO_ROOTS: &[(&str, &str, &[&str])] = &[
    ("staging_job", "customers", &[]),
    ("products_job", "products", &[]),
    ("marts_job", "orders", &["staging_job"]),
    ("inventory_job", "inventory", &["products_job"]),
];

#[test]
fn given_a_group_run_with_failed_members_when_it_ends_then_its_run_failed_names_each_root_failure_and_what_it_held_back()
 {
    let test_cases = [
        GroupRootFailureTestCase {
            description: "SQLite: one root failure held back two later jobs through a skipped one",
            backend: Backend::Sqlite,
            jobs: CHAIN,
            failing: &["staging_job"],
            claims: 1,
            expected_root_failures: vec![(
                "staging_job",
                "customers",
                vec!["inventory_job", "marts_job"],
                vec!["inventory", "orders"],
            )],
            expected_alerts: 1,
        },
        GroupRootFailureTestCase {
            description: "SQLite: two independent root failures, each with its own job held back",
            backend: Backend::Sqlite,
            jobs: TWO_ROOTS,
            failing: &["staging_job", "products_job"],
            claims: 2,
            expected_root_failures: vec![
                (
                    "products_job",
                    "products",
                    vec!["inventory_job"],
                    vec!["inventory"],
                ),
                (
                    "staging_job",
                    "customers",
                    vec!["marts_job"],
                    vec!["orders"],
                ),
            ],
            expected_alerts: 1,
        },
        GroupRootFailureTestCase {
            description: "SQLite: a group run that succeeds has no root failure and no run_failed",
            backend: Backend::Sqlite,
            jobs: TWO_ROOTS,
            failing: &[],
            claims: 4,
            expected_root_failures: Vec::new(),
            expected_alerts: 0,
        },
        GroupRootFailureTestCase {
            description: "SQLite: a node two members build is held back by the one that failed it",
            backend: Backend::Sqlite,
            jobs: SHARED,
            failing: &["restage_job"],
            claims: 2,
            expected_root_failures: vec![(
                "restage_job",
                "customers",
                vec!["marts_job"],
                vec!["orders"],
            )],
            expected_alerts: 1,
        },
        GroupRootFailureTestCase {
            description: "PostgreSQL: one root failure held back two later jobs through a skipped one",
            backend: Backend::Postgres,
            jobs: CHAIN,
            failing: &["staging_job"],
            claims: 1,
            expected_root_failures: vec![(
                "staging_job",
                "customers",
                vec!["inventory_job", "marts_job"],
                vec!["inventory", "orders"],
            )],
            expected_alerts: 1,
        },
        GroupRootFailureTestCase {
            description: "PostgreSQL: two independent root failures, each with its own job held back",
            backend: Backend::Postgres,
            jobs: TWO_ROOTS,
            failing: &["staging_job", "products_job"],
            claims: 2,
            expected_root_failures: vec![
                (
                    "products_job",
                    "products",
                    vec!["inventory_job"],
                    vec!["inventory"],
                ),
                (
                    "staging_job",
                    "customers",
                    vec!["marts_job"],
                    vec!["orders"],
                ),
            ],
            expected_alerts: 1,
        },
        GroupRootFailureTestCase {
            description: "PostgreSQL: a group run that succeeds has no root failure and no run_failed",
            backend: Backend::Postgres,
            jobs: TWO_ROOTS,
            failing: &[],
            claims: 4,
            expected_root_failures: Vec::new(),
            expected_alerts: 0,
        },
        GroupRootFailureTestCase {
            description: "PostgreSQL: a node two members build is held back by the one that failed it",
            backend: Backend::Postgres,
            jobs: SHARED,
            failing: &["restage_job"],
            claims: 2,
            expected_root_failures: vec![(
                "restage_job",
                "customers",
                vec!["marts_job"],
                vec!["orders"],
            )],
            expected_alerts: 1,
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
            publish_snapshot(store, &group_snapshot(location, test_case.jobs))
                .await
                .expect("publish");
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
            for _ in 0..test_case.claims {
                advance_groups::<SqlRunHost>(store, &lease, (&limits, scope))
                    .await
                    .expect("advance");
                let claim = claim_next_run::<SqlRunHost>(store, &lease, &limits, Some(scope))
                    .await
                    .expect("claim")
                    .expect("a member is ready");
                let job = claim.request.job_key.clone().unwrap_or_default();
                let outcome = [
                    (NodeOutcome::Success, RunOutcome::Success),
                    (NodeOutcome::Failed, RunOutcome::Failed),
                ][usize::from(test_case.failing.contains(&job.as_str()))];
                finish(store, &claim, outcome).await;
            }
            for _ in 0..4 {
                advance_groups::<SqlRunHost>(store, &lease, (&limits, scope))
                    .await
                    .expect("finish the group");
            }

            let expected: Vec<JobGroupRootFailure> = test_case
                .expected_root_failures
                .iter()
                .map(|(job, node, jobs, nodes)| JobGroupRootFailure {
                    job_key: (*job).into(),
                    node_key: Some((*node).into()),
                    blocked_jobs: jobs.iter().map(|j| (*j).into()).collect(),
                    blocked_nodes: nodes.iter().map(|n| (*n).into()).collect(),
                    blocked_node_count: i64::try_from(nodes.len()).expect("count"),
                })
                .collect();
            let transaction = begin(store, TransactionMode::Read).await.expect("begin");
            let (transaction, read) =
                root_failures::<crate::runs::models::SqlRunHost>(transaction, group)
                    .await
                    .expect("read");
            commit(transaction).await.expect("commit");
            assert_eq!(
                read, expected,
                "{}: the run page's read",
                test_case.description
            );

            let alerts: Vec<(Vec<JobGroupRootFailure>, Option<i64>)> = rows(
                store,
                "SELECT payload FROM recall_events WHERE event_type='platform_run_failed' AND run_id=$1",
                vec![Parameter::Text(group.to_string())],
            )
            .await
            .iter()
            .map(|alert| {
                let platform = &json_column(&alert["payload"])["platform"];
                (
                    serde_json::from_value(platform["root_failures"].clone()).expect("root failures"),
                    platform["root_failure_count"].as_i64(),
                )
            })
            .collect();
            assert_eq!(
                alerts,
                vec![
                    (expected.clone(), i64::try_from(expected.len()).ok());
                    test_case.expected_alerts
                ],
                "{}: the group run's run_failed",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
