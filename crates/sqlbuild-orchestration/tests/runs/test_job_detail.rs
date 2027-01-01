//! One job's declaration reads like the job list; a full-refresh launch needs run.rewrite_history down to group children and records it.

use crate::runs::models::SqlRunHost;
use dagnet_server::runs::main::execution::advance_groups::advance_groups;
use std::collections::BTreeMap;
use std::num::NonZeroU32;

use serde_json::json;
use uuid::Uuid;

use crate::authorization::models::Action;
use crate::authorization::tests::role_helpers::{
    SUPPORT_ROLE, assign, credentials, orders_grant, role_fixture,
};
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::_helpers::requests::job::frozen_group_children;
use crate::runs::main::{
    listings::list_runs::list_runs, requests::request_person_run::request_person_run,
};
use crate::runs::models::{JobRunRequest, PersonRunRequest, RunRecord, RunRequest, RunWindow};
use crate::runs::tests::helpers::{json_column, rows, snapshot};
use crate::runs::tests::test_types::{ExactKeyPlanner, JobDetailTestCase};
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_auth::access::models::BuiltinRole;
use dagnet_auth::access::models::RoleAssignmentRequest;
use dagnet_auth::credentials::main::identities::create_principal::create_principal;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::declarations::main::list_person_jobs::list_person_jobs;
use dagnet_server::declarations::main::read_person_job::read_person_job;
use dagnet_server::declarations::models::ServerJobConcurrencyCaps;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{Parameter, TransactionMode};

#[test]
fn given_published_jobs_when_people_read_and_launch_them_then_listing_view_and_rewrite_history_gate_them()
 {
    let test_cases = [
        JobDetailTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_order: ["daily_orders", "customers"],
        },
        JobDetailTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_order: ["daily_orders", "customers"],
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let roles = role_fixture(store).await;
            let mut input = snapshot(roles.location_id);
            input.generation = 2;
            input.documents.insert(
                "roles".into(),
                json!({SUPPORT_ROLE: {"description": "Answer order questions",
                    "grants": [orders_grant(json!(["view"]), &["orders"])]}}),
            );
            input.documents.insert("jobs".into(), json!({
                "daily_orders": {"description": "Build orders", "selection": ["orders"], "settings": {
                    "vars": "{\"api_key\": \"orders-key-123\"}",
                    "defer_to": "/srv/orders/state",
                    "defer_sources_to": "production",
                    "warehouse": "postgres://orders:orders-db-pass@warehouse.example.test/orders",
                    "concurrency": 4},
                    "select": "orders", "targets": ["development"],
                    "declared_at": {"path": "orchestration/jobs.py", "line": 7},
                    "owner": "Orders team", "overlap": "skip",
                    "job_concurrency_limits": {"warehouse": {"amount": 3, "limit": 4}},
                    "resolved_concurrency": {"limit": 4},
                    "on_failure": {"retries": 2, "retry_delay_seconds": 300}},
                "customers": {"description": "Build customers", "selection": ["customers"]},
                "mirror_customers": {"description": "Copy customers", "selection": ["customers"],
                    "work": {"clone": {"from": "production", "hard_copy": true, "concurrency": 6}}},
            }));
            input.documents.insert(
                "groups".into(),
                json!({"orders_group": {
                "description": "Orders, then customers", "selection": ["customers", "orders"],
                "job_concurrency_limits": {"warehouse": {"amount": 1, "limit": 4}},
                "jobs": {"customers": ["daily_orders"], "daily_orders": []},
                "wait_reasons": {"customers": [
                    {"upstream_job": "daily_orders", "from_node": "orders", "to_node": "customers"}]}}}),
            );
            input
                .nodes
                .get_mut("orders")
                .expect("orders node")
                .definition = json!({"materialization": "table",
                    "config": {"critical": true, "cursor_type": "integer"}});
            input
                .nodes
                .get_mut("customers")
                .expect("customers node")
                .definition = json!({"materialization": "table", "deps": ["orders"], "config": {"cursor_type": "timestamp"}});
            publish_snapshot(store, &input).await.expect("publish jobs");
            let administrator = (&roles.context, credentials(&roles.administrator));
            let location = roles.location_id;
            let caps = ServerJobConcurrencyCaps {
                sandbox_workers: BTreeMap::from([(
                    (location, "development".to_owned()),
                    BTreeMap::from([("warehouse".to_owned(), NonZeroU32::new(2).expect("cap"))]),
                )]),
            };
            let read = |who, job: &'static str| {
                read_person_job::<Action, SqlRunHost>(
                    store,
                    who,
                    (location, "development", job),
                    (DefaultRole::None, &caps),
                )
            };

            let job = read(administrator, "daily_orders")
                .await
                .expect("administrator")
                .expect("published job");
            assert_eq!(
                (
                    json!(job.settings),
                    json!(job.variables),
                    json!(job.member_of),
                    job.members.len()
                ),
                (
                    json!({"concurrency": 4, "defer_to": "[REDACTED]",
                        "defer_sources_to": "production",
                        "warehouse": "postgres://orders:[REDACTED]@warehouse.example.test/orders"}),
                    json!([{"name": "api_key", "value": "orders-key-123"}]),
                    json!(["orders_group"]),
                    0
                ),
                "{}: an administrator sees variables' values, a deferral path is withheld, a target name shows, URI passwords are redacted",
                test_case.description
            );
            assert_eq!(
                (
                    job.select.as_deref(),
                    job.exclude.as_deref(),
                    json!(job.targets),
                    json!(job.declared_at),
                    job.cursor_type.as_deref()
                ),
                (
                    Some("orders"),
                    None,
                    json!(["development"]),
                    json!({"path": "orchestration/jobs.py", "line": 7}),
                    Some("integer")
                ),
                "{}: the selector as written, its targets, where it is declared and its nodes' cursor type",
                test_case.description
            );
            let clone = read(administrator, "mirror_customers")
                .await
                .expect("administrator")
                .expect("published clone job");
            assert_eq!(
                json!(clone.settings),
                json!({"from_target": "production", "hard_copy": true, "concurrency": 6}),
                "{}: a clone job's settings are the flags its run executes with",
                test_case.description
            );
            let listed = list_person_jobs::<Action, SqlRunHost>(
                store,
                administrator,
                (location, "development"),
                (DefaultRole::None, &caps),
            )
            .await
            .expect("administrator lists jobs");
            let policies =
                |owner: &Option<String>, overlap, on_failure| json!([owner, overlap, on_failure]);
            assert_eq!(
                (
                    policies(&job.owner, job.overlap, job.on_failure),
                    listed
                        .iter()
                        .map(|record| (
                            record.job_key.as_str(),
                            policies(&record.owner, record.overlap, record.on_failure)
                        ))
                        .collect::<Vec<_>>()
                ),
                (
                    json!(["Orders team", "skip", {"retries": 2, "retry_delay_seconds": 300}]),
                    vec![
                        ("customers", json!([null, "queue", null])),
                        (
                            "daily_orders",
                            json!(["Orders team", "skip", {"retries": 2, "retry_delay_seconds": 300}])
                        ),
                        ("mirror_customers", json!([null, "queue", null])),
                        ("orders_group", json!([null, "queue", null]))
                    ]
                ),
                "{}: owner, overlap and retries read as declared, and an undeclared job queues without retries",
                test_case.description
            );
            let group = read(administrator, "orders_group")
                .await
                .expect("administrator")
                .expect("published group");
            assert_eq!(
                (
                    group.select,
                    json!(group.targets),
                    group.declared_at,
                    group.cursor_type
                ),
                (None, json!([]), None, None),
                "{}: a snapshot without authored text reads as before, and mixed cursor types give none",
                test_case.description
            );
            assert_eq!(
                group
                    .members
                    .iter()
                    .map(|member| (member.job_key.as_str(), json!(member.waits_for)))
                    .collect::<Vec<_>>(),
                [
                    (test_case.expected_order[0], json!([])),
                    (test_case.expected_order[1], json!(["daily_orders"]))
                ],
                "{}: members in run order, not name order, with their waits",
                test_case.description
            );
            assert_eq!(
                (
                    json!(group.members[1].reasons),
                    json!(job.job_concurrency_limits),
                    (job.concurrency, json!(job.resolved_concurrency)),
                    json!(listed[1].job_concurrency_limits),
                    (listed[1].concurrency, json!(listed[1].resolved_concurrency)),
                    json!(group.job_concurrency_limits),
                    json!(group.resolved_concurrency)
                ),
                (
                    json!([{"upstream_job": "daily_orders", "from_node": "orders", "to_node": "customers"}]),
                    json!([{"job_concurrency_limit": "warehouse", "amount": 3, "limit": 4, "cap": 2, "server_limit": 2,
                        "clamped": true, "shared_with": ["orders_group"]}]),
                    (Some(4), json!({"limit": 4})),
                    json!([{"job_concurrency_limit": "warehouse", "amount": 3, "limit": 4, "cap": 2, "server_limit": 2,
                        "clamped": true, "shared_with": ["orders_group"]}]),
                    (Some(4), json!({"limit": 4})),
                    json!([{"job_concurrency_limit": "warehouse", "amount": 1, "limit": 4, "cap": 2, "server_limit": 2,
                        "clamped": false, "shared_with": ["daily_orders"]}]),
                    json!(null)
                ),
                "{}: a member's node-level reasons, each job concurrency limit against this server's cap with what shares it, and the run's concurrency",
                test_case.description
            );
            assert!(
                read(administrator, "nightly")
                    .await
                    .expect("administrator")
                    .is_none(),
                "{}: an unknown job is not found",
                test_case.description
            );
            let member = (&roles.context, roles.member_id);
            for job in ["daily_orders", "nightly"] {
                assert!(
                    matches!(read(member, job).await, Err(ControlError::Denied { .. })),
                    "{}: view on one node does not list the target, and refusal hides whether {job} exists",
                    test_case.description
                );
            }

            let operator = create_principal(store, &roles.context, "orders-operator")
                .await
                .expect("operator");
            assign(
                store,
                (&roles.context, &roles.administrator),
                RoleAssignmentRequest {
                    principal_id: operator,
                    role: BuiltinRole::Operator.into(),
                    location_id: None,
                    target: None,
                    revoke: false,
                },
            )
            .await;
            let operator_job = read((&roles.context, operator), "daily_orders")
                .await
                .expect("operator")
                .expect("published job");
            assert_eq!(
                json!(operator_job.variables),
                json!([{"name": "api_key"}]),
                "{}: without view.sql the job's variables show by name only",
                test_case.description
            );
            let launch = |job_key: &str| JobRunRequest {
                run_id: Uuid::now_v7(),
                location_id: location,
                target: "development".into(),
                job_key: job_key.into(),
                reason: "Rebuild orders from scratch".into(),
                priority: 0,
                window: None,
                full_refresh: true,
                select: Vec::new(),
                exclude: Vec::new(),
            };
            let refused = launch("daily_orders");
            assert!(
                matches!(
                    request_person_run(
                        store,
                        (&roles.context, operator),
                        PersonRunRequest::Job(&ExactKeyPlanner, &refused)
                    )
                    .await,
                    Err(ControlError::Denied { .. })
                ),
                "{}: an operator may run the job but not rewrite its history",
                test_case.description
            );
            let both = JobRunRequest {
                window: Some(RunWindow::Integer { start: 1, end: 2 }),
                ..launch("daily_orders")
            };
            assert!(
                matches!(
                    request_person_run(
                        store,
                        administrator,
                        PersonRunRequest::Job(&ExactKeyPlanner, &both)
                    )
                    .await,
                    Err(ControlError::Invalid(_))
                ),
                "{}: a window and a full refresh are refused together",
                test_case.description
            );
            let group_launch = launch("orders_group");
            let full_job = launch("daily_orders");
            for request in [full_job.clone(), group_launch.clone()] {
                assert!(
                    request_person_run(
                        store,
                        administrator,
                        PersonRunRequest::Job(&ExactKeyPlanner, &request)
                    )
                    .await
                    .expect("administrator launch"),
                    "{}: an administrator may rebuild from scratch",
                    test_case.description
                );
                let stored = rows(
                    store,
                    "SELECT request_json FROM sqb_runs WHERE run_id=$1",
                    vec![Parameter::Id(request.run_id)],
                )
                .await;
                assert_eq!(
                    json_column(&stored[0]["request_json"])["settings"]["full_refresh"],
                    json!(true),
                    "{}: the frozen request carries the full refresh",
                    test_case.description
                );
            }
            let plain = JobRunRequest {
                full_refresh: false,
                ..launch("customers")
            };
            request_person_run(
                store,
                administrator,
                PersonRunRequest::Job(&ExactKeyPlanner, &plain),
            )
            .await
            .expect("ordinary launch");
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let scope = (location, "development");
            advance_groups::<SqlRunHost>(store, &lease, (&BTreeMap::new(), scope))
                .await
                .expect("start the group");
            let runs = list_runs(store, scope, 50).await.expect("runs").runs;
            let rewrites = |matches: &dyn Fn(&RunRecord) -> bool| {
                runs.iter()
                    .filter(|run| matches(run))
                    .map(|run| run.rewrite_history)
                    .collect::<Vec<_>>()
            };
            assert_eq!(
                (
                    rewrites(&|run| run.run_id == full_job.run_id),
                    rewrites(&|run| run.run_id == group_launch.run_id),
                    rewrites(&|run| run.run_id == plain.run_id),
                ),
                (vec![true], vec![true], vec![false]),
                "{}: full refreshes record that they rewrite history, an ordinary run does not",
                test_case.description
            );
            let children = rewrites(&|run| run.parent_run_id == Some(group_launch.run_id));
            assert!(
                !children.is_empty() && children.iter().all(|flag| *flag),
                "{}: started group children record the full refresh: {children:?}",
                test_case.description
            );
            let stored = rows(
                store,
                "SELECT request_json FROM sqb_runs WHERE run_id=$1",
                vec![Parameter::Id(group_launch.run_id)],
            )
            .await;
            let parent: RunRequest =
                serde_json::from_value(json_column(&stored[0]["request_json"])).expect("request");
            let transaction = begin(store, TransactionMode::Read).await.expect("read");
            let (transaction, children) = frozen_group_children(transaction, &parent)
                .await
                .expect("children");
            commit(transaction).await.expect("commit");
            assert!(
                children.len() == 2
                    && children
                        .iter()
                        .all(|child| child.settings.get("full_refresh") == Some(&json!(true))),
                "{}: every group child rebuilds from scratch",
                test_case.description
            );
            // Jobs and runs stored before the rename spell their limits `pools`, and still read.
            let respell = match test_case.backend {
                Backend::Sqlite => "replace({column}, '\"job_concurrency_limits\"', '\"pools\"')",
                Backend::Postgres => {
                    "replace({column}::text, '\"job_concurrency_limits\"', '\"pools\"')::jsonb"
                }
            };
            let transaction = begin(store, TransactionMode::Write).await.expect("begin");
            let (transaction, _) = query(
                transaction,
                &format!(
                    "UPDATE sqb_jobs SET definition_json={}",
                    respell.replace("{column}", "definition_json")
                ),
                vec![],
            )
            .await
            .expect("respell stored jobs");
            let (transaction, _) = query(
                transaction,
                &format!(
                    "UPDATE sqb_runs SET request_json={} WHERE run_id=$1",
                    respell.replace("{column}", "request_json")
                ),
                vec![Parameter::Id(group_launch.run_id)],
            )
            .await
            .expect("respell a stored run");
            commit(transaction).await.expect("commit");
            let stored = rows(
                store,
                "SELECT request_json FROM sqb_runs WHERE run_id=$1",
                vec![Parameter::Id(group_launch.run_id)],
            )
            .await;
            let old_request = json_column(&stored[0]["request_json"]);
            let reread: RunRequest =
                serde_json::from_value(old_request.clone()).expect("old request");
            let old_job = read(administrator, "daily_orders")
                .await
                .expect("administrator")
                .expect("published job");
            assert_eq!(
                (
                    old_request.get("pools").is_some() && !parent.job_concurrency_limits.is_empty(),
                    json!(reread.job_concurrency_limits),
                    json!(old_job.job_concurrency_limits)
                ),
                (
                    true,
                    json!(parent.job_concurrency_limits),
                    json!(job.job_concurrency_limits)
                ),
                "{}: a run and a job stored with `pools` read their job concurrency limits unchanged",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
