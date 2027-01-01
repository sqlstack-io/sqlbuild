//! Published-job requests freeze execution inputs and audit atomically on both databases.

use crate::runs::models::SqlRunHost;
use std::collections::{BTreeMap, BTreeSet};

use crate::runs::main::listings::list_runs::list_runs;
use crate::runs::main::requests::request_job_run::request_job_run;
use crate::runs::models::{JobRunRequest, RunWindow};
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use crate::store_recall::tests::helpers::read_recall_events;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::groups::models::RunStatus;
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use dagnet_server::runs::models::RunOrigin;
use serde_json::json;
use uuid::Uuid;

use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::fault_helpers::{install_fault, remove_fault};
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::tests::helpers::selected_nodes;
use crate::runs::tests::helpers::snapshot;
use crate::runs::tests::test_types::{RunLifecycleTestCase, TransactionFault};

#[test]
fn given_a_published_job_when_requested_and_retried_after_redeploy_then_audit_and_frozen_execution_commit_once()
 {
    let test_cases = [
        RunLifecycleTestCase {
            description: "SQLite queues and audits the pinned job exactly once",
            backend: Backend::Sqlite,
            expected_status: RunStatus::Queued,
        },
        RunLifecycleTestCase {
            description: "PostgreSQL queues and audits the pinned job exactly once",
            backend: Backend::Postgres,
            expected_status: RunStatus::Queued,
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
            let context = AuditContext {
                actor: "test-operator".into(),
                granting_role: "control-store-owner".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            let mut input = snapshot(location_id);
            let mut source = input.nodes["orders"].clone();
            source.kind = "source".into();
            input.nodes.insert("warehouse_orders".into(), source);
            input.documents.insert("jobs".into(), json!({"daily_orders": {
                "description": "Build orders from the warehouse source", "selection": ["orders", "warehouse_orders"],
                "settings": {"full_refresh": true}, "job_concurrency_limits": {"orders-load": {"amount": 1, "limit": 100}}
            }}));
            let published = publish_snapshot(store, &input).await.expect("publish job");
            let request = JobRunRequest {
                run_id: Uuid::now_v7(),
                location_id,
                target: "development".into(),
                job_key: "daily_orders".into(),
                reason: "Refresh orders".into(),
                priority: 7,
                window: Some(RunWindow::Timestamp {
                    start: "2026-07-03T01:17:23+05:30".parse().expect("start"),
                    end: "2026-07-04T01:17:23+05:30".parse().expect("end"),
                }),
                full_refresh: false,
                select: Vec::new(),
                exclude: Vec::new(),
            };
            for invalid in [
                JobRunRequest {
                    target: "production".into(),
                    ..request.clone()
                },
                JobRunRequest {
                    location_id: Uuid::now_v7(),
                    ..request.clone()
                },
                JobRunRequest {
                    job_key: "unknown_job".into(),
                    ..request.clone()
                },
                JobRunRequest {
                    reason: " ".into(),
                    ..request.clone()
                },
                JobRunRequest {
                    window: Some(RunWindow::Integer { start: 11, end: 3 }),
                    ..request.clone()
                },
                JobRunRequest {
                    window: Some(RunWindow::Timestamp {
                        start: "2026-07-04T01:17:23Z".parse().expect("start"),
                        end: "2026-07-03T01:17:23Z".parse().expect("end"),
                    }),
                    ..request.clone()
                },
                JobRunRequest {
                    window: Some(RunWindow::Timestamp {
                        start: "2026-07-04T01:17:23Z".parse().expect("start"),
                        end: "2026-07-04T01:17:23Z".parse().expect("end"),
                    }),
                    ..request.clone()
                },
            ] {
                assert!(
                    request_job_run(store, (&context, None), &invalid)
                        .await
                        .is_err()
                );
            }
            let fault = TransactionFault {
                description: "manual run audit failure",
                table: "sqb_security_audit",
                operation: "INSERT",
                condition: "",
                sqlite_body: "SELECT RAISE(ABORT,'injected audit failure')",
                postgres_body: "RAISE EXCEPTION 'injected audit failure'",
            };
            install_fault(store, &fault).await;
            assert!(
                request_job_run(store, (&context, None), &request)
                    .await
                    .is_err()
            );
            remove_fault(store, &fault).await;
            assert!(
                list_runs(store, (location_id, "development"), 10)
                    .await
                    .expect("rolled back projection")
                    .runs
                    .is_empty()
            );
            assert!(
                read_recall_events(store, 0, 100)
                    .await
                    .expect("rolled back facts")
                    .is_empty()
            );
            let (first, retry) = tokio::join!(
                request_job_run(store, (&context, None), &request),
                request_job_run(store, (&context, None), &request)
            );
            assert_ne!(
                first.expect("first request"),
                retry.expect("concurrent retry")
            );
            let facts = read_recall_events(store, 0, 100)
                .await
                .expect("request facts");
            assert_eq!(facts.len(), 2);
            input.generation = 2;
            input.image_id = Some("sha256:synthetic-orders-image-2".into());
            input.documents.get_mut("jobs").expect("jobs")["daily_orders"]["selection"] =
                json!(["inventory"]);
            input.documents.get_mut("jobs").expect("jobs")["daily_orders"]["settings"] =
                json!({"full_refresh": false});
            publish_snapshot(store, &input).await.expect("redeploy");
            assert!(
                !request_job_run(store, (&context, None), &request)
                    .await
                    .expect("retry keeps original snapshot")
            );
            let mut changed = request.clone();
            changed.reason = "Different request".into();
            assert!(
                request_job_run(store, (&context, None), &changed)
                    .await
                    .is_err()
            );
            changed = request.clone();
            changed.window = Some(RunWindow::Integer { start: 3, end: 11 });
            assert!(
                request_job_run(store, (&context, None), &changed)
                    .await
                    .is_err()
            );
            let other_actor = AuditContext {
                actor: "other-operator".into(),
                ..context.clone()
            };
            assert!(
                request_job_run(store, (&other_actor, None), &request)
                    .await
                    .is_err()
            );
            assert_eq!(
                read_recall_events(store, 0, 100)
                    .await
                    .expect("no duplicate facts"),
                facts
            );
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let limits = BTreeMap::from([(
                "orders-load".into(),
                std::num::NonZeroU32::new(1).expect("positive group limit"),
            )]);
            let claim = claim_next_run::<SqlRunHost>(store, &lease, &limits, None)
                .await
                .expect("claim")
                .expect("queued request");
            assert_eq!(claim.request.run_id, request.run_id);
            assert_eq!(claim.request.snapshot_id, published.snapshot_id);
            assert_eq!(claim.request.origin, RunOrigin::Backfill);
            assert_eq!(
                claim.request.window,
                Some(RunWindow::Timestamp {
                    start: "2026-07-02T19:47:23Z".parse().expect("normalized start"),
                    end: "2026-07-03T19:47:23Z".parse().expect("normalized end"),
                })
            );
            assert_eq!(
                claim.request.image_id.as_deref(),
                Some("sha256:synthetic-orders-image")
            );
            assert_eq!(
                claim.request.selection,
                ["orders".into(), "warehouse_orders".into()].into()
            );
            assert_eq!(claim.request.write_set, ["orders".into()].into());
            assert_eq!(
                claim.request.settings,
                BTreeMap::from([("full_refresh".into(), json!(true))])
            );
            assert_eq!(
                claim
                    .request
                    .job_concurrency_limits
                    .keys()
                    .cloned()
                    .collect::<BTreeSet<String>>(),
                BTreeSet::from(["orders-load".to_owned()])
            );
            assert_eq!(claim.request.priority, 7);
            assert_eq!(claim.request.requested_by, "test-operator");
            let fresh = JobRunRequest {
                run_id: Uuid::now_v7(),
                window: Some(RunWindow::Integer { start: 7, end: 7 }),
                ..request.clone()
            };
            assert!(
                request_job_run(store, (&context, None), &fresh)
                    .await
                    .expect("new request uses redeploy")
            );
            let runs = list_runs(store, (location_id, "development"), 10)
                .await
                .expect("queued jobs")
                .runs;
            assert_eq!(runs.len(), 2);
            assert_eq!(
                runs.iter()
                    .find(|run| run.run_id == fresh.run_id)
                    .expect("new run")
                    .status,
                test_case.expected_status,
                "{}",
                test_case.description
            );
            assert_eq!(
                selected_nodes(store, fresh.run_id).await,
                ["inventory".into()].into()
            );
            close_test_store(fixture).await;
        });
    }
}
