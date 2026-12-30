//! A cancelled run's listing says how the server stopped its worker: the SIGTERM, its grace, the SIGKILL and the exit code it ended the run with.

use crate::runs::models::SqlRunHost;
use std::collections::BTreeMap;

use serde_json::json;
use uuid::Uuid;

use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::store_helpers::close_test_store;
use crate::control_store::tests::store_helpers::open_test_store;
use crate::control_store::tests::store_helpers::run;
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::main::listings::list_runs::list_runs;
use crate::runs::models::{RunChange, RunChangeRequest};
use crate::runs::tests::helpers::{queue, request, snapshot};
use crate::runs::tests::test_types::WorkerStopTestCase;
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::groups::models::RunStatus;
use dagnet_server::run_process::models::RunProcessSignal;
use dagnet_server::runs::main::execution::change_run::change_run;
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use dagnet_server::runs::models::RunAuthority;
use dagnet_server::runs::models::RunOutcome;
use dagnet_server::runs::models::RunReasonCode;

#[test]
fn given_a_cancelled_run_whose_worker_was_signalled_when_runs_are_listed_then_it_says_how_its_worker_stopped()
 {
    let expected_stop = json!({"sigterm_at": "2031-01-01T00:00:10Z", "grace_seconds": 60,
        "sigkill_at": "2031-01-01T00:01:10Z", "exit_code": 137});
    let test_cases = [
        WorkerStopTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_stop: expected_stop.clone(),
        },
        WorkerStopTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_stop,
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
            queue(store, &request(scope, 1, 0, &["orders"])).await;
            let claim = claim_next_run::<SqlRunHost>(store, &lease, &BTreeMap::new(), None)
                .await
                .expect("claim")
                .expect("available");
            queue(store, &request(scope, 2, 0, &["customers"])).await;
            let operator = AuditContext {
                actor: "test-operator".into(),
                granting_role: "operator".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            for run_id in [claim.request.run_id, Uuid::from_u128(2)] {
                let cancel = RunChangeRequest {
                    event_id: Uuid::now_v7(),
                    run_id,
                    claim_id: None,
                    change: RunChange::CancelRequested {
                        actor: operator.actor.clone(),
                        reason: "Stop the orders build".into(),
                    },
                };
                change_run::<SqlRunHost>(store, RunAuthority::Operator(&operator), &cancel)
                    .await
                    .expect("cancel");
            }
            let scheduler = |change: RunChange| RunChangeRequest {
                event_id: Uuid::now_v7(),
                run_id: claim.request.run_id,
                claim_id: Some(claim.claim_id),
                change,
            };
            for (signal, at) in [
                (RunProcessSignal::Terminate, "2031-01-01T00:00:10Z"),
                (RunProcessSignal::Kill, "2031-01-01T00:01:10Z"),
            ] {
                let signalled = scheduler(RunChange::WorkerSignalled {
                    signal,
                    at: at.parse().expect("time"),
                    grace_seconds: 60,
                });
                change_run::<SqlRunHost>(store, RunAuthority::Scheduler(&lease), &signalled)
                    .await
                    .expect("record the signal");
            }
            let finished = scheduler(RunChange::Finished {
                outcome: RunOutcome::Cancelled,
                reason: "the worker was killed after its grace period".into(),
                reason_code: Some(RunReasonCode::Cancelled),
                exit_code: Some(137),
                help: None,
            });
            change_run::<SqlRunHost>(store, RunAuthority::Scheduler(&lease), &finished)
                .await
                .expect("end the run");
            let listed: BTreeMap<Uuid, _> = list_runs(store, (location, "development"), 10)
                .await
                .expect("runs")
                .runs
                .into_iter()
                .map(|run| (run.run_id, (run.status, json!(run.worker_stop))))
                .collect();
            assert_eq!(
                listed,
                BTreeMap::from([
                    (
                        claim.request.run_id,
                        (RunStatus::Cancelled, test_case.expected_stop.clone())
                    ),
                    (Uuid::from_u128(2), (RunStatus::Cancelled, json!(null))),
                ]),
                "{}: the signalled run's stop survives its end; a run cancelled before launch had no worker to stop",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
