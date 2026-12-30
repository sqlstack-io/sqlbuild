//! Run requests stored before 0.245 still carry `concurrency_groups`, and job group runs stored before the `job_group` rename say `group`; the server reads both, so such runs still claim, retry, rerun and cancel. A listed run reads each field from its stored request once, however many nodes the request selects.

use crate::runs::models::SqlRunHost;
use std::collections::BTreeMap;

use serde_json::json;
use uuid::Uuid;

use crate::authorization::tests::location_helpers::create_location;
use crate::authorization::tests::role_helpers::{credentials, role_fixture};
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::main::listings::list_runs::list_runs;
use crate::runs::main::requests::request_job_run::request_job_run;
use crate::runs::main::requests::request_rerun::request_rerun;
use crate::runs::models::JobRunRequest;
use crate::runs::tests::claim_helpers::finish;
use crate::runs::tests::helpers::{
    age_stored_requests, group_snapshot, request, request_runs, respell_stored_group_requests,
    snapshot,
};
use crate::runs::tests::test_types::{
    ListedRequestTestCase, StoredJobGroupRequestTestCase, StoredRequestTestCase,
};
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::groups::models::RunStatus;
use dagnet_server::runs::main::execution::advance_groups::advance_groups;
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use dagnet_server::runs::models::CancelRunRequest;
use dagnet_server::runs::models::RerunRequest;
use dagnet_server::runs::models::RunOutcome;
use dagnet_server::runs::models::{NodeOutcome, RunOrigin};
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{Parameter, TransactionMode};

#[test]
fn given_requests_stored_before_0_245_when_the_server_reads_them_then_runs_claim_retry_rerun_and_cancel()
 {
    let test_cases = [
        StoredRequestTestCase {
            description: "SQLite store upgraded from before 0.245",
            backend: Backend::Sqlite,
            expected_outcomes: (
                true,
                RunOrigin::Rerun,
                RunStatus::Queued,
                RunStatus::Cancelled,
            ),
        },
        StoredRequestTestCase {
            description: "PostgreSQL store upgraded from before 0.245",
            backend: Backend::Postgres,
            expected_outcomes: (
                true,
                RunOrigin::Rerun,
                RunStatus::Queued,
                RunStatus::Cancelled,
            ),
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
            let location = roles.location_id;
            let mut input = snapshot(location);
            input.generation = 2;
            input.documents.insert(
                "jobs".into(),
                json!({"orders": {"description": "Build orders", "selection": ["orders", "customers"],
                    "on_failure": {"retries": 1, "retry_delay_seconds": 0}}}),
            );
            publish_snapshot(store, &input).await.expect("publish");
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let limits = BTreeMap::new();
            let scope = (location, "development");
            let source = JobRunRequest {
                run_id: Uuid::now_v7(),
                location_id: location,
                target: "development".into(),
                job_key: "orders".into(),
                reason: "Build".into(),
                priority: 0,
                window: None,
                full_refresh: false,
                select: Vec::new(),
                exclude: Vec::new(),
            };
            request_job_run(store, (&roles.context, None), &source)
                .await
                .expect("request orders");
            age_stored_requests(store).await;

            let first = claim_next_run::<SqlRunHost>(store, &lease, &limits, Some(scope))
                .await
                .expect("claim a stored request")
                .expect("the source run");
            finish(store, &first, (NodeOutcome::Failed, RunOutcome::Failed)).await;
            age_stored_requests(store).await;
            let retry = claim_next_run::<SqlRunHost>(store, &lease, &limits, Some(scope))
                .await
                .expect("claim the retry of a stored request")
                .expect("the retry");
            finish(store, &retry, (NodeOutcome::Failed, RunOutcome::Failed)).await;
            age_stored_requests(store).await;

            let rerun = RerunRequest {
                run_id: Uuid::now_v7(),
                source_run_id: source.run_id,
                from_failure: true,
                reason: "Rerun by hand".into(),
                priority: 0,
                nodes: Vec::new(),
            };
            request_rerun(store, (&roles.context, None), &rerun)
                .await
                .expect("rerun a stored request");
            let status = |runs: &[crate::runs::models::RunRecord]| {
                runs.iter()
                    .find(|record| record.run_id == rerun.run_id)
                    .map(|record| record.status)
            };
            let rerun_status = status(&list_runs(store, scope, 20).await.expect("list").runs);
            age_stored_requests(store).await;
            dagnet_server::runs::main::requests::cancel_person_run::cancel_person_run::<
                crate::runs::models::SqlRunHost,
            >(
                store,
                (&roles.context, credentials(&roles.administrator)),
                &CancelRunRequest {
                    run_id: rerun.run_id,
                    event_id: Uuid::now_v7(),
                    reason: "Stop the rerun".into(),
                    force: false,
                },
            )
            .await
            .expect("cancel a stored request");
            let cancelled = status(&list_runs(store, scope, 20).await.expect("list").runs);

            assert_eq!(
                (
                    first.request.run_id == source.run_id,
                    retry.request.origin,
                    rerun_status.expect("the rerun is listed"),
                    cancelled.expect("the cancelled rerun is listed"),
                ),
                test_case.expected_outcomes,
                "{}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_job_group_run_stored_with_kind_group_when_the_server_advances_it_then_its_member_claims()
{
    let test_cases = [
        StoredJobGroupRequestTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_claim: ("orders_job", true),
        },
        StoredJobGroupRequestTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_claim: ("orders_job", true),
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
            publish_snapshot(
                store,
                &group_snapshot(location, &[("orders_job", "orders", &[])]),
            )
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
                    reason: "Build the nightly job group".into(),
                    priority: 0,
                    window: None,
                    full_refresh: false,
                    select: Vec::new(),
                    exclude: Vec::new(),
                },
            )
            .await
            .expect("request the job group");
            respell_stored_group_requests(store).await;
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let limits = BTreeMap::new();
            let scope = (location, "development");
            advance_groups::<SqlRunHost>(store, &lease, (&limits, scope))
                .await
                .expect("advance a job group run stored as group");
            let claim = claim_next_run::<SqlRunHost>(store, &lease, &limits, Some(scope))
                .await
                .expect("claim a member")
                .expect("the member run");

            assert_eq!(
                (
                    claim.request.job_key.as_deref().expect("member job"),
                    claim.request.parent_run_id == Some(group),
                ),
                test_case.expected_claim,
                "{}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_stored_request_setting_every_listed_field_beside_thousands_of_nodes_when_its_run_is_listed_then_it_is_read_once_and_each_field_lists()
 {
    // The run's own threads replace its jobs'; the jobs' warehouse stays. Ad hoc jobs list in wait order, not by name.
    let listed = json!({
        "rewrite_history": true,
        "narrowing": {"select": ["orders"], "exclude": ["customers"]},
        "settings": {"from_target": "production", "threads": 8, "warehouse": "small"},
        "window": {"kind": "integer", "start": 3, "end": 11},
        "member_attempt": 2,
        "work": {"command": "clone", "clone_from": "production"},
        "stale_reads": [{"node_key": "model:orders", "built_on_generation": 1,
            "changed_in_generation": 2, "built_by_run_id": Uuid::from_u128(9)}],
        "adhoc_jobs": ["sync_customers", "daily_orders"],
    });
    let test_cases = [
        ListedRequestTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_request_reads: 1,
            expected_listed: listed.clone(),
        },
        ListedRequestTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_request_reads: 1,
            expected_listed: listed,
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let location_id = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            let published = publish_snapshot(store, &snapshot(location_id))
                .await
                .expect("snapshot");
            let queued = request((location_id, published.snapshot_id), 1, 0, &["orders"]);
            request_runs(store, std::slice::from_ref(&queued)).await;
            let nodes: Vec<String> = (0..2_000).map(|n| format!("model:orders_{n:04}")).collect();
            let mut frozen = serde_json::to_value(&queued).expect("request");
            for (key, value) in [
                ("selection", json!(nodes)),
                ("write_set", json!(nodes)),
                ("command", json!("clone")),
                (
                    "narrowing",
                    json!({"select": ["orders"], "exclude": ["customers"]}),
                ),
                (
                    "settings",
                    json!({"from_target": "production", "threads": 8}),
                ),
                ("job_settings", json!({"threads": 4, "warehouse": "small"})),
                ("window", json!({"kind": "integer", "start": 3, "end": 11})),
                ("member_attempt", json!(2)),
                (
                    "stale_reads",
                    test_case.expected_listed["stale_reads"].clone(),
                ),
                ("rewrite_history", json!(true)),
                (
                    "adhoc_group",
                    json!({"declaration": {"jobs": {
                    "daily_orders": ["sync_customers"], "sync_customers": []}}}),
                ),
            ] {
                frozen[key] = value;
            }
            let transaction = begin(store, TransactionMode::Write).await.expect("begin");
            let (transaction, _) = query(
                transaction,
                "UPDATE sqb_runs SET request_json=$1, status='success' WHERE run_id=$2",
                vec![Parameter::Json(frozen), Parameter::Id(queued.run_id)],
            )
            .await
            .expect("store the request");
            commit(transaction).await.expect("commit");

            let listing = list_runs(store, (location_id, "development"), 50)
                .await
                .expect("runs");
            let record =
                serde_json::to_value(listing.runs.first().expect("the run lists")).expect("record");
            let fields = test_case.expected_listed.as_object().expect("fields");

            assert_eq!(
                (
                    <SqlRunHost as dagnet_server::runs::types::RunHost>::RUN_FIELDS
                        .matches("request_json")
                        .count(),
                    listing.unreadable.len(),
                    fields
                        .keys()
                        .map(|key| (key.clone(), record[key].clone()))
                        .collect::<serde_json::Map<String, serde_json::Value>>(),
                ),
                (test_case.expected_request_reads, 0, fields.clone(),),
                "{}: the listing reads the stored request once, and lists each field it holds",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
