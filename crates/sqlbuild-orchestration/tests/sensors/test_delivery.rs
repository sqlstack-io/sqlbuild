use crate::declarations::models::TriggerRecord;
use crate::sensors::models::SensorDefinition;
use std::collections::BTreeSet;

use chrono::{DurationRound, TimeDelta, Utc};
use serde_json::json;
use uuid::Uuid;

use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::fault_helpers::{install_fault, remove_fault};
use crate::control_store::tests::fault_types::TransactionFault;
use crate::control_store::tests::replica_helpers::second_store;
use crate::control_store::tests::store_helpers::{
    close_store, close_test_store, open_test_store, run,
};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::main::listings::list_runs::list_runs;
use crate::runs::main::requests::request_job_run::request_job_run;
use crate::runs::models::JobRunRequest;
use crate::runs::tests::helpers::selected_nodes;
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::sensors::tests::helpers::{append_events, change, evaluations, snapshot};
use crate::sensors::tests::helpers::{complete_starting_job, drain_sensor};
use crate::sensors::tests::test_types::SensorTestCase;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::declarations::main::list_triggers::list_triggers;
use dagnet_server::scheduler::models::TriggerChange;
use dagnet_server::sensors::main::begin_sensor_evaluation::begin_sensor_evaluation;
use dagnet_server::sensors::models::SensorEvaluationOutcome;
use dagnet_store::store::testing::{set_database_clock, with_database_clock};

#[test]
fn given_paged_platform_events_when_sensor_publication_fails_then_retry_is_atomic_and_reset_deduplicates()
 {
    let test_cases = [
        SensorTestCase {
            description: "SQLite sensor delivery",
            backend: Backend::Sqlite,
            expected_runs: 54,
        },
        SensorTestCase {
            description: "PostgreSQL sensor delivery",
            backend: Backend::Postgres,
            expected_runs: 54,
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            let now = Utc::now()
                .duration_trunc(TimeDelta::seconds(1))
                .expect("second");
            // The database clock moves only when the test steps it, so the lease never expires mid-test.
            with_database_clock(now, async {
                migrate_store(store).await.expect("migrate");
                let location = create_location(store, "orders", "test-admin")
                    .await
                    .expect("location");
                publish_snapshot(store, &snapshot(location))
                    .await
                    .expect("publish sensor");
                let trigger = list_triggers::<TriggerRecord>(store, location, "development")
                    .await
                    .expect("triggers")
                    .remove(0);
                let lease = acquire_lease(store, (Uuid::now_v7(), None))
                    .await
                    .expect("elect")
                    .expect("leader");
                append_events(store, 0..105, now).await;
                let requested = begin_sensor_evaluation::<SensorDefinition>(
                    store,
                    &lease,
                    (trigger.trigger_id, None),
                )
                .await
                .expect("request")
                .expect("due");
                let replica = second_store(store).await;
                assert_eq!(
                    begin_sensor_evaluation::<SensorDefinition>(
                        &replica,
                        &lease,
                        (trigger.trigger_id, None)
                    )
                    .await
                    .expect("recover pending"),
                    Some(requested.clone())
                );
                for table in [
                    "sqb_runs",
                    "sqb_run_requests",
                    "sqb_sensor_evaluation_events",
                ] {
                    let point = TransactionFault {
                        description: "fail sensor transaction",
                        table,
                        operation: "INSERT",
                        condition: "",
                        sqlite_body: "SELECT RAISE(ABORT, 'injected sensor failure')",
                        postgres_body: "RAISE EXCEPTION 'injected sensor failure'",
                    };
                    install_fault(store, &point).await;
                    assert!(
                        complete_starting_job(store, &lease, &requested)
                            .await
                            .is_err(),
                        "{table}"
                    );
                    remove_fault(store, &point).await;
                    assert!(
                        list_runs(store, (location, "development"), 1000)
                            .await
                            .expect("rolled back runs")
                            .runs
                            .is_empty(),
                        "{table}"
                    );
                    assert_eq!(
                        evaluations(store).await.len(),
                        1,
                        "only requested survives {table}"
                    );
                }
                assert_eq!(
                    complete_starting_job(&replica, &lease, &requested)
                        .await
                        .expect("retry first event"),
                    1
                );
                assert_eq!(
                    complete_starting_job(store, &lease, &requested)
                        .await
                        .expect("retry completion"),
                    0
                );
                assert_eq!(
                    drain_sensor(store, &lease, trigger.trigger_id).await,
                    52,
                    "each remaining event is its own tick, due at once while events wait"
                );
                // Committed later, but its occurrence precedes every earlier event.
                append_events(store, 106..107, now - TimeDelta::days(1)).await;
                assert_eq!(
                    drain_sensor(store, &lease, trigger.trigger_id).await,
                    1,
                    "a late arrival is delivered in storage order"
                );
                change(store, trigger.trigger_id, TriggerChange::ResetCursor).await;
                set_database_clock(now + TimeDelta::seconds(1));
                let replay = begin_sensor_evaluation::<SensorDefinition>(
                    store,
                    &lease,
                    (trigger.trigger_id, None),
                )
                .await
                .expect("replay")
                .expect("due");
                assert_eq!(replay.cursor.event_storage_id, 0);
                assert_eq!(
                    complete_starting_job(store, &lease, &replay)
                        .await
                        .expect("replay the first event"),
                    1
                );
                assert_eq!(
                    drain_sensor(store, &lease, trigger.trigger_id).await,
                    53,
                    "a reset delivers every event again"
                );
                let runs = list_runs(store, (location, "development"), 1000)
                    .await
                    .expect("queued runs")
                    .runs;
                assert_eq!(
                    runs.len(),
                    test_case.expected_runs,
                    "{}: reset never requeues an existing run key",
                    test_case.description
                );
                for run in &runs {
                    assert_eq!(
                        selected_nodes(store, run.run_id).await,
                        BTreeSet::from(["orders".into()])
                    );
                }
                let facts = evaluations(store).await;
                assert_eq!(
                    facts.len(),
                    2 * (1 + 52 + 1 + 1 + 53),
                    "each tick records its request and its completion"
                );
                assert!(facts.iter().all(|fact| matches!(
                    fact.outcome,
                    SensorEvaluationOutcome::Requested | SensorEvaluationOutcome::Completed { .. }
                )));
                close_store(replica).await;
            })
            .await;
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_skip_overlap_job_with_an_active_run_when_a_sensor_matches_then_it_records_skips_instead_of_queueing()
 {
    let test_cases = [
        SensorTestCase {
            description: "SQLite sensor skip",
            backend: Backend::Sqlite,
            expected_runs: 1,
        },
        SensorTestCase {
            description: "PostgreSQL sensor skip",
            backend: Backend::Postgres,
            expected_runs: 1,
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
            let mut input = snapshot(location);
            input.documents.insert(
                "jobs".into(),
                json!({"orders": {"description": "Refresh orders", "selection": ["orders"], "overlap": "skip"}}),
            );
            publish_snapshot(store, &input)
                .await
                .expect("publish sensor");
            let trigger = list_triggers::<TriggerRecord>(store, location, "development")
                .await
                .expect("triggers")
                .remove(0);
            let active = Uuid::now_v7();
            request_job_run(
                store,
                (
                    &AuditContext {
                        actor: "test-operator".into(),
                        granting_role: "control-store-owner".into(),
                        request_id: Uuid::now_v7(),
                        ip_address: None,
                    },
                    None,
                ),
                &JobRunRequest {
                    run_id: active,
                    location_id: location,
                    target: "development".into(),
                    job_key: "orders".into(),
                    reason: "Refresh by hand".into(),
                    priority: 0,
                    window: None,
                    full_refresh: false,
                    select: Vec::new(),
                    exclude: Vec::new(),
                },
            )
            .await
            .expect("a person's run queues regardless of overlap");
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            // The first fixture event is a tick-overdue event, which the sensor matches.
            append_events(store, 0..1, Utc::now()).await;
            let requested = begin_sensor_evaluation::<SensorDefinition>(
                store,
                &lease,
                (trigger.trigger_id, None),
            )
            .await
            .expect("request")
            .expect("due");
            assert_eq!(
                complete_starting_job(store, &lease, &requested)
                    .await
                    .expect("complete"),
                0,
                "{}",
                test_case.description
            );
            let facts = evaluations(store).await;
            let Some(SensorEvaluationOutcome::Completed {
                run_ids, skipped, ..
            }) = facts.last().map(|fact| fact.outcome.clone())
            else {
                panic!("a completed evaluation, not {facts:?}");
            };
            assert!(run_ids.is_empty(), "{}", test_case.description);
            assert_eq!(
                skipped
                    .iter()
                    .map(|skip| skip.active_run_id)
                    .collect::<Vec<_>>(),
                vec![active],
                "{}: the matched event names the active run",
                test_case.description
            );
            assert_eq!(
                list_runs(store, (location, "development"), 100)
                    .await
                    .expect("runs")
                    .runs
                    .len(),
                test_case.expected_runs,
                "{}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
