use crate::runs::models::SqlRunHost;
use std::collections::BTreeMap;
use std::num::NonZeroU32;

use crate::runs::main::listings::list_runs::list_runs;
use crate::runs::models::{RunChange, RunChangeRequest};
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use crate::store_recall::tests::helpers::read_recall_events;
use dagnet_server::lost_runs::models::StaleClaimTimeout;
use dagnet_server::runs::main::execution::change_run::change_run;
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use dagnet_server::runs::models::RunAuthority;
use dagnet_store::store::errors::ControlError;
use uuid::Uuid;

use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::fault_helpers::{install_fault, remove_fault};
use crate::control_store::tests::lease_helpers::expire_lease;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::tests::helpers::{job_concurrency_slots, queue, request, snapshot};
use crate::runs::tests::test_types::{ClaimFailureTestCase, TransactionFault};

#[test]
fn given_failures_during_claim_publication_when_retried_then_claims_slots_liveness_facts_and_projection_commit_together()
 {
    let test_cases = [
        ClaimFailureTestCase {
            description: "SQLite rolls back every claim-publication failure window",
            backend: Backend::Sqlite,
            expected_run: 1,
        },
        ClaimFailureTestCase {
            description: "PostgreSQL rolls back every claim-publication failure window",
            backend: Backend::Postgres,
            expected_run: 1,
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
            let mut input = request(
                (location, published.snapshot_id),
                1,
                1,
                &["customers", "orders"],
            );
            input
                .job_concurrency_limits
                .insert("warehouse".into(), job_concurrency_slots(1, 100));
            queue(store, &input).await;
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let limits = BTreeMap::from([(
                "warehouse".into(),
                NonZeroU32::new(1).expect("positive limit"),
            )]);
            let facts = read_recall_events(store, 0, 100)
                .await
                .expect("requested and queued facts");
            let projected = list_runs(store, (location, "development"), 100)
                .await
                .expect("queued projection")
                .runs;
            for (table, operation) in [
                ("sqb_write_claims", "INSERT"),
                ("sqb_concurrency_slots", "INSERT"),
                ("recall_events", "INSERT"),
                ("sqb_runs", "UPDATE"),
            ] {
                let point = TransactionFault {
                    description: "claim publication failure",
                    table,
                    operation,
                    condition: "",
                    sqlite_body: "SELECT RAISE(ABORT,'injected claim failure')",
                    postgres_body: "RAISE EXCEPTION 'injected claim failure'",
                };
                install_fault(store, &point).await;
                assert!(
                    claim_next_run::<SqlRunHost>(store, &lease, &limits, None)
                        .await
                        .is_err(),
                    "{} at {table}",
                    point.description
                );
                remove_fault(store, &point).await;
                assert_eq!(
                    read_recall_events(store, 0, 100)
                        .await
                        .expect("rolled back claim fact"),
                    facts
                );
                assert_eq!(
                    list_runs(store, (location, "development"), 100)
                        .await
                        .expect("rolled back claim projection")
                        .runs,
                    projected
                );
            }
            let expiry = TransactionFault {
                description: "claim fence expires before commit",
                table: "sqb_runs",
                operation: "UPDATE",
                condition: "WHEN NEW.worker_instance IS NOT NULL AND OLD.worker_instance IS NULL",
                sqlite_body: "UPDATE sqb_scheduler_lease SET expires_at='2000-01-01T00:00:00.000000Z'",
                postgres_body: "UPDATE sqb_scheduler_lease SET expires_at='2000-01-01T00:00:00.000000Z'",
            };
            install_fault(store, &expiry).await;
            assert!(
                matches!(
                    claim_next_run::<SqlRunHost>(store, &lease, &limits, None).await,
                    Err(ControlError::Fenced(_))
                ),
                "{}",
                expiry.description
            );
            remove_fault(store, &expiry).await;
            let claim = claim_next_run::<SqlRunHost>(store, &lease, &limits, None)
                .await
                .expect("retry complete claim")
                .expect("no leaked claims or slots");
            assert_eq!(claim.request, input);
            assert_eq!(
                claim.request.run_id,
                Uuid::from_u128(test_case.expected_run),
                "{}",
                test_case.description
            );
            assert!(
                claim_next_run::<SqlRunHost>(store, &lease, &limits, None)
                    .await
                    .expect("already claimed run is not relaunched")
                    .is_none()
            );
            expire_lease(store).await;
            let next = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("take over")
                .expect("new leader");
            let launched = RunChangeRequest {
                event_id: Uuid::now_v7(),
                run_id: input.run_id,
                claim_id: Some(claim.claim_id),
                change: RunChange::Launched {
                    container_id: Some("synthetic-orders-worker".into()),
                },
            };
            assert!(
                matches!(
                    change_run::<SqlRunHost>(store, RunAuthority::Scheduler(&lease), &launched)
                        .await,
                    Err(ControlError::Fenced(_))
                ),
                "a former leader cannot acknowledge a launch after takeover"
            );
            assert!(
                change_run::<SqlRunHost>(store, RunAuthority::Scheduler(&next), &launched)
                    .await
                    .expect("successor reconciles the existing claim")
            );
            assert!(
                !dagnet_server::health::models::Liveness::from(store)
                    .heartbeat::<crate::runs::models::SqlRunHost>(
                        (input.run_id, claim.claim_id),
                        StaleClaimTimeout::default()
                    )
                    .await
                    .expect("workers remain alive through scheduler failover")
                    .cancel_requested
            );
            close_test_store(fixture).await;
        });
    }
}
