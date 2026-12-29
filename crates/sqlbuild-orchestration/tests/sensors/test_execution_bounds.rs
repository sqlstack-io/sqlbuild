//! A wide group forces multiple predicate chunks; the last node is not optional.

use crate::declarations::models::TriggerRecord;
use crate::runs::models::SqlRunHost;
use crate::sensors::models::SensorDefinition;
use dagnet_server::runs::main::execution::advance_groups::advance_groups;
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use std::time::Duration;

use serde_json::json;
use uuid::Uuid;

use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::lease_helpers::extend_lease_through_test;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::main::requests::request_job_run::request_job_run;
use crate::runs::models::{JobRunRequest, RunChange, RunChangeRequest};
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::sensors::tests::helpers::complete_starting_job;
use crate::sensors::tests::helpers::snapshot;
use crate::sensors::tests::test_types::SensorTestCase;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::declarations::main::list_triggers::list_triggers;
use dagnet_server::runs::main::execution::change_run::change_run;
use dagnet_server::runs::models::NodeOutcome;
use dagnet_server::runs::models::RunAuthority;
use dagnet_server::runs::models::RunOutcome;
use dagnet_server::sensors::main::begin_sensor_evaluation::begin_sensor_evaluation;

#[test]
fn given_a_wide_group_when_only_the_last_node_has_not_started_then_all_chunks_must_match_within_a_bounded_evaluation()
 {
    let test_cases = [
        SensorTestCase {
            description: "SQLite wide executed-node predicate",
            backend: Backend::Sqlite,
            expected_runs: 1,
        },
        SensorTestCase {
            description: "PostgreSQL wide executed-node predicate",
            backend: Backend::Postgres,
            expected_runs: 1,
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
            let mut input = snapshot(location);
            let node = input.nodes["orders"].clone();
            let selection: Vec<String> = (0..501)
                .map(|index| format!("model:orders_{index:04}"))
                .collect();
            input
                .nodes
                .extend(selection.iter().map(|key| (key.clone(), node.clone())));
            input.documents.insert(
                "jobs".into(),
                json!({
                    "source": {"description": "Wide source", "selection": selection},
                    "destination": {"description": "Destination", "selection": ["orders"]}
                }),
            );
            input.documents.insert("groups".into(), json!({
                "wide_orders": {"description": "Wide group", "selection": selection, "jobs": {"source": []}}
            }));
            input.documents.insert("triggers".into(), json!({
                "executed": {"description": "All source nodes must execute", "function": "start_destination", "code_hash": "v1", "timeout_seconds": 60,
                    "when": {"kind": "run_event", "job_key": "wide_orders", "kinds": ["completed"], "executed_successfully": selection},
                    "minimum_interval_seconds": 1}
            }));
            publish_snapshot(store, &input)
                .await
                .expect("publish wide predicate");
            let elected = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let lease = extend_lease_through_test(store, elected).await;
            let limits = std::collections::BTreeMap::new();
            let scope = (location, "development");
            for include_last in [true, false] {
                let parent = Uuid::now_v7();
                let context = AuditContext {
                    actor: "test-admin".into(),
                    granting_role: "control-store-owner".into(),
                    request_id: Uuid::now_v7(),
                    ip_address: None,
                };
                request_job_run(
                    store,
                    (&context, None),
                    &JobRunRequest {
                        run_id: parent,
                        location_id: location,
                        target: "development".into(),
                        job_key: "wide_orders".into(),
                        reason: "Exercise wide execution evidence".into(),
                        priority: 10,
                        window: None,
                        full_refresh: false,
                        select: Vec::new(),
                        exclude: Vec::new(),
                    },
                )
                .await
                .expect("request");
                advance_groups::<SqlRunHost>(store, &lease, (&limits, scope))
                    .await
                    .expect("admit parent");
                let claim = claim_next_run::<SqlRunHost>(store, &lease, &limits, Some(scope))
                    .await
                    .expect("claim")
                    .expect("child");
                assert_eq!(claim.request.parent_run_id, Some(parent));
                let changes = std::iter::once(RunChange::Started)
                    .chain(
                        selection
                            .iter()
                            .filter(|key| include_last || key.as_str() != "model:orders_0500")
                            .map(|key| RunChange::NodeStarted {
                                node_key: key.clone(),
                            }),
                    )
                    .chain(selection.iter().map(|key| RunChange::NodeFinished {
                        node_key: key.clone(),
                        outcome: NodeOutcome::Success,
                        rows_affected: None,
                        table_rows: None,
                        no_change_reason: None,
                        error_code: None,
                        skipped_because_of: None,
                        error_message: None,
                        phase: None,
                        action: None,
                        warnings: Vec::new(),
                        soft_skip: false,
                    }))
                    .chain(std::iter::once(RunChange::Finished {
                        outcome: RunOutcome::Success,
                        reason: "All logical nodes succeed".into(),
                        reason_code: None,
                        exit_code: None,
                        help: None,
                    }))
                    .collect::<Vec<_>>();
                for change in &changes {
                    change_run::<SqlRunHost>(
                        store,
                        RunAuthority::RunProcess {
                            run_id: claim.request.run_id,
                            claim_id: claim.claim_id,
                        },
                        &RunChangeRequest {
                            event_id: Uuid::now_v7(),
                            run_id: claim.request.run_id,
                            claim_id: Some(claim.claim_id),
                            change: change.clone(),
                        },
                    )
                    .await
                    .expect("real node evidence");
                }
                advance_groups::<SqlRunHost>(store, &lease, (&limits, scope))
                    .await
                    .expect("finish parent");
            }
            let trigger = list_triggers::<TriggerRecord>(store, location, "development")
                .await
                .expect("triggers")
                .remove(0);
            let evaluation = begin_sensor_evaluation::<SensorDefinition>(
                store,
                &lease,
                (trigger.trigger_id, None),
            )
            .await
            .expect("request evaluation")
            .expect("due");
            let count = tokio::time::timeout(
                Duration::from_secs(5),
                complete_starting_job(store, &lease, &evaluation),
            )
            .await
            .expect("wide predicate must not hold the write lock unboundedly")
            .expect("complete");
            assert_eq!(count, test_case.expected_runs, "{}", test_case.description);
            close_test_store(fixture).await;
        });
    }
}
