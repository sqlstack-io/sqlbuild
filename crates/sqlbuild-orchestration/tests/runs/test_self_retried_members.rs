//! A member whose failed asset retries itself gets no automatic member retry, even beside a failed model.

use std::collections::BTreeMap;

use serde_json::json;
use uuid::Uuid;

use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::main::requests::request_job_run::request_job_run;
use crate::runs::models::{JobRunRequest, RunChange, SqlRunHost};
use crate::runs::tests::claim_helpers::{node_finished, report};
use crate::runs::tests::helpers::snapshot;
use crate::runs::tests::test_types::SelfRetriedMemberTestCase;
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::snapshots::models::SnapshotNode;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::runs::main::execution::advance_groups::advance_groups;
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use dagnet_server::runs::main::lifecycle::list_runs_in::list_runs_in;
use dagnet_server::runs::models::{NodeOutcome, RunOutcome};
use dagnet_server::runs::types::RunsListing;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::TransactionMode;

#[test]
fn given_a_member_whose_asset_retries_itself_when_it_and_an_independent_model_fail_then_the_member_is_not_retried()
 {
    let test_cases = [
        SelfRetriedMemberTestCase {
            description: "SQLite: the failed asset spent its own retries",
            backend: Backend::Sqlite,
            own_retry: true,
            expected_attempts: &[1],
        },
        SelfRetriedMemberTestCase {
            description: "PostgreSQL: the failed asset spent its own retries",
            backend: Backend::Postgres,
            own_retry: true,
            expected_attempts: &[1],
        },
        SelfRetriedMemberTestCase {
            description: "SQLite: an asset without its own policy takes the job's member retry",
            backend: Backend::Sqlite,
            own_retry: false,
            expected_attempts: &[1, 2],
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
            let definition =
                json!({"name": "customer_export", "deps": [], "own_retry": test_case.own_retry});
            input.nodes.insert(
                "customer_export".into(),
                SnapshotNode {
                    kind: "asset".into(),
                    definition,
                    raw_sql: None,
                    compiled_sql: None,
                    python_source: Some("def customer_export(ctx):\n    return 1\n".into()),
                },
            );
            input.documents.insert(
                "jobs".into(),
                json!({
                    "staging_job": {"description": "Stage customers and export them",
                        "selection": ["customer_export", "customers"],
                        "on_failure": {"retries": 2, "retry_delay_seconds": 0}}
                }),
            );
            input.documents.insert(
                "groups".into(),
                json!({"nightly_job_group": {
                    "description": "Stage customers", "selection": ["customer_export", "customers"],
                    "jobs": {"staging_job": []}
                }}),
            );
            publish_snapshot(store, &input).await.expect("publish");
            let context = AuditContext {
                actor: "test-operator".into(),
                granting_role: "control-store-owner".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            request_job_run(
                store,
                (&context, None),
                &JobRunRequest {
                    run_id: Uuid::now_v7(),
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
            for change in [
                RunChange::Started,
                node_finished("customer_export", NodeOutcome::Failed),
                node_finished("customers", NodeOutcome::Failed),
                RunChange::Finished {
                    outcome: RunOutcome::Failed,
                    reason: "synthetic member failed".into(),
                    reason_code: None,
                    exit_code: Some(1),
                    help: None,
                },
            ] {
                report(store, &first, change).await;
            }
            advance_groups::<SqlRunHost>(store, &lease, (&limits, scope))
                .await
                .expect("advance after the failure");
            let transaction = begin(store, TransactionMode::Read).await.expect("begin");
            let (transaction, (queued, _)) =
                list_runs_in::<SqlRunHost>(transaction, scope, RunsListing::Queue(20))
                    .await
                    .expect("queue");
            commit(transaction).await.expect("commit");
            let mut attempts: Vec<i64> = vec![1];
            attempts.extend(
                queued
                    .iter()
                    .filter(|record| record.job_key.as_deref() == Some("staging_job"))
                    .filter_map(|record| record.member_attempt.map(i64::from)),
            );
            assert_eq!(
                attempts, test_case.expected_attempts,
                "{}",
                test_case.description
            );
            completed += 1;
            close_test_store(fixture).await;
        });
    }
    assert_eq!(completed, 3, "both backends run");
}
