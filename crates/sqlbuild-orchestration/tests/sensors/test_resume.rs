//! A paused sensor turned back on catches up on, or skips, the events from while it was paused, exactly as chosen; a new sensor starts from now.

use crate::declarations::models::TriggerRecord;
use serde_json::json;
use uuid::Uuid;

use crate::authorization::tests::role_helpers::{credentials, role_fixture};
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use dagnet_server::declarations::main::list_triggers::list_triggers;
use dagnet_server::scheduler::main::change_person_triggers::change_person_triggers;
use dagnet_server::scheduler::models::{TriggerBatchOutcome, TriggerChange, TriggerChangeRequest};

use crate::authorization::models::Action;
use crate::runs::main::listings::list_runs::list_runs;
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::sensors::models::SensorDefinition;
use crate::sensors::tests::helpers::{
    append_events, change, complete_starting_job, completed_events, drain_sensor, snapshot,
    statuses, turn_on,
};
use crate::sensors::tests::test_types::{
    BatchResumeTestCase, DeployResumeTestCase, OperatorResumeTestCase,
};
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::scheduler::models::{SensorChoiceNeeded, SensorResume};
use dagnet_server::sensors::main::begin_sensor_evaluation::begin_sensor_evaluation;
use dagnet_server::sensors::main::read_person_sensor::read_person_sensor;
use dagnet_server::sensors::models::PausedBacklog;

const BEFORE_PAUSE: &str = "platform:00000000-0000-0000-0000-0000000003e8";
const PAUSED: [&str; 3] = [
    "platform:00000000-0000-0000-0000-0000000003ee",
    "platform:00000000-0000-0000-0000-0000000003f0",
    "platform:00000000-0000-0000-0000-0000000003f2",
];
const AFTER_RESUME: &str = "platform:00000000-0000-0000-0000-0000000003f4";

#[test]
fn given_a_paused_sensor_with_missed_events_when_an_operator_turns_it_on_then_it_catches_up_or_skips_exactly_as_chosen()
 {
    let test_cases = [
        OperatorResumeTestCase {
            description: "SQLite: skip starts nothing from the paused period, nor from the tick still out",
            backend: Backend::Sqlite,
            on_resume: None,
            in_flight: 0..1,
            paused_events: 6..12,
            resume: Some(SensorResume::Skip),
            expected_refusal: None,
            expected_events: &[],
        },
        OperatorResumeTestCase {
            description: "PostgreSQL: catch up finishes the tick still out, then calls each missed event once, in order",
            backend: Backend::Postgres,
            on_resume: None,
            in_flight: 0..1,
            paused_events: 6..12,
            resume: Some(SensorResume::CatchUp),
            expected_refusal: None,
            expected_events: &[BEFORE_PAUSE, PAUSED[0], PAUSED[1], PAUSED[2]],
        },
        OperatorResumeTestCase {
            description: "SQLite: on_resume skip applies when the operator doesn't choose",
            backend: Backend::Sqlite,
            on_resume: Some("skip"),
            in_flight: 0..0,
            paused_events: 6..12,
            resume: None,
            expected_refusal: None,
            expected_events: &[],
        },
        OperatorResumeTestCase {
            description: "SQLite: the operator's catch up overrides on_resume skip",
            backend: Backend::Sqlite,
            on_resume: Some("skip"),
            in_flight: 0..0,
            paused_events: 6..12,
            resume: Some(SensorResume::CatchUp),
            expected_refusal: None,
            expected_events: &PAUSED,
        },
        OperatorResumeTestCase {
            description: "PostgreSQL: with neither a choice nor on_resume, turning it on is refused and names the backlog",
            backend: Backend::Postgres,
            on_resume: None,
            in_flight: 0..0,
            paused_events: 6..12,
            resume: None,
            expected_refusal: Some(
                "invalid control-plane data: sensor health_orders has 3 events from while it was paused",
            ),
            expected_events: &[],
        },
        OperatorResumeTestCase {
            description: "SQLite: with no missed events it turns on without a choice",
            backend: Backend::Sqlite,
            on_resume: None,
            in_flight: 0..0,
            paused_events: 6..6,
            resume: None,
            expected_refusal: None,
            expected_events: &[],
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
            input.documents.get_mut("triggers").expect("triggers")["health_orders"]["on_resume"] =
                json!(test_case.on_resume);
            publish_snapshot(store, &input)
                .await
                .expect("publish sensor");
            let trigger = list_triggers::<TriggerRecord>(store, roles.location_id, "development")
                .await
                .expect("triggers")
                .remove(0);
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            append_events(store, test_case.in_flight.clone(), chrono::Utc::now()).await;
            let in_flight: Vec<_> = begin_sensor_evaluation::<SensorDefinition>(
                store,
                &lease,
                (trigger.trigger_id, None),
            )
            .await
            .expect("request")
            .into_iter()
            .collect();
            change(store, trigger.trigger_id, TriggerChange::Pause).await;
            append_events(store, test_case.paused_events.clone(), chrono::Utc::now()).await;
            let paused = read_person_sensor::<Action, SensorDefinition>(
                store,
                (&roles.context, credentials(&roles.administrator)),
                ((roles.location_id, "development"), (trigger.trigger_id, 10)),
                DefaultRole::None,
            )
            .await
            .expect("read")
            .expect("sensor")
            .paused
            .expect("paused");
            let turned_on = turn_on(store, trigger.trigger_id, test_case.resume).await;

            let refusal = turned_on.err().map(|error| error.to_string());
            for in_flight in &in_flight {
                complete_starting_job(store, &lease, in_flight)
                    .await
                    .expect("the tick still out completes or is fenced");
            }
            drain_sensor(store, &lease, trigger.trigger_id).await;
            let runs = list_runs(store, (roles.location_id, "development"), 100)
                .await
                .expect("runs")
                .runs
                .len();
            assert_eq!(
                (
                    refusal
                        .as_deref()
                        .and_then(|text| text.split(" (paused at ").next()),
                    paused.backlog,
                    paused.paused_at.is_some(),
                    completed_events(store).await,
                    runs
                ),
                (
                    test_case.expected_refusal,
                    PausedBacklog {
                        events: test_case.paused_events.clone().step_by(2).count()
                            + test_case.in_flight.clone().count(),
                        more: false,
                    },
                    true,
                    test_case
                        .expected_events
                        .iter()
                        .map(|event| (*event).to_owned())
                        .collect::<Vec<_>>(),
                    test_case.expected_events.len()
                ),
                "{}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_new_paused_or_polling_sensor_when_a_deploy_turns_it_on_or_gives_it_a_when_then_on_resume_decides_and_events_from_before_never_arrive()
 {
    let test_cases = [
        DeployResumeTestCase {
            description: "SQLite: on_resume catch up delivers the paused period once, in order",
            backend: Backend::Sqlite,
            on_resume: Some("catch_up"),
            first_status: "paused",
            first_when: None,
            expected_events: &[PAUSED[0], PAUSED[1], PAUSED[2], AFTER_RESUME],
        },
        DeployResumeTestCase {
            description: "PostgreSQL: without on_resume a deploy starts it from now",
            backend: Backend::Postgres,
            on_resume: None,
            first_status: "paused",
            first_when: None,
            expected_events: &[AFTER_RESUME],
        },
        DeployResumeTestCase {
            description: "SQLite: a running polling sensor given a `when` starts from now",
            backend: Backend::Sqlite,
            on_resume: None,
            first_status: "running",
            first_when: Some(serde_json::Value::Null),
            expected_events: &[AFTER_RESUME],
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
            append_events(store, 0..6, chrono::Utc::now()).await;
            let mut input = snapshot(roles.location_id);
            input.generation = 2;
            let sensor =
                &mut input.documents.get_mut("triggers").expect("triggers")["health_orders"];
            let when = sensor["when"].clone();
            sensor["default_status"] = json!(test_case.first_status);
            sensor["on_resume"] = json!(test_case.on_resume);
            sensor["when"] = test_case.first_when.clone().unwrap_or_else(|| when.clone());
            publish_snapshot(store, &input)
                .await
                .expect("publish a new paused sensor");
            let trigger = list_triggers::<TriggerRecord>(store, roles.location_id, "development")
                .await
                .expect("triggers")
                .remove(0);
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            append_events(store, 6..12, chrono::Utc::now()).await;
            let sensor =
                &mut input.documents.get_mut("triggers").expect("triggers")["health_orders"];
            sensor["default_status"] = json!("running");
            sensor["when"] = when;
            input.generation += 1;
            publish_snapshot(store, &input)
                .await
                .expect("deploy the sensor running");
            drain_sensor(store, &lease, trigger.trigger_id).await;
            append_events(store, 12..13, chrono::Utc::now()).await;
            drain_sensor(store, &lease, trigger.trigger_id).await;
            let runs = list_runs(store, (roles.location_id, "development"), 100)
                .await
                .expect("runs")
                .runs
                .len();
            assert_eq!(
                (completed_events(store).await, runs),
                (
                    test_case
                        .expected_events
                        .iter()
                        .map(|event| (*event).to_owned())
                        .collect::<Vec<_>>(),
                    test_case.expected_events.len()
                ),
                "{}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_batch_turning_on_paused_sensors_when_one_in_the_middle_needs_a_choice_then_none_changes_until_it_has_one()
 {
    let test_cases = [
        BatchResumeTestCase {
            description: "PostgreSQL: enable",
            backend: Backend::Postgres,
            middle: TriggerChange::Enable { resume: None },
            expected_needed: "health_orders",
        },
        BatchResumeTestCase {
            description: "SQLite: reset to code",
            backend: Backend::Sqlite,
            middle: TriggerChange::ResetDefault { resume: None },
            expected_needed: "health_orders",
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
            let triggers = input.documents.get_mut("triggers").expect("triggers");
            let sensor = triggers["health_orders"].clone();
            for (name, on_resume) in [("first_orders", "catch_up"), ("last_orders", "skip")] {
                triggers[name] = sensor.clone();
                triggers[name]["on_resume"] = json!(on_resume);
            }
            publish_snapshot(store, &input)
                .await
                .expect("publish sensors");
            let ids: Vec<(String, Uuid)> = ["first_orders", "health_orders", "last_orders"]
                .iter()
                .map(|name| (*name).to_owned())
                .zip(
                    list_triggers::<TriggerRecord>(store, roles.location_id, "development")
                        .await
                        .expect("triggers")
                        .into_iter()
                        .map(|trigger| (trigger.name, trigger.trigger_id))
                        .collect::<std::collections::BTreeMap<_, _>>()
                        .into_values(),
                )
                .collect();
            for (_, trigger_id) in &ids {
                change(store, *trigger_id, TriggerChange::Pause).await;
            }
            append_events(store, 6..12, chrono::Utc::now()).await;
            let batch = |middle: TriggerChange| -> Vec<TriggerChangeRequest> {
                ids.iter()
                    .enumerate()
                    .map(|(index, (_, trigger_id))| TriggerChangeRequest {
                        event_id: Uuid::now_v7(),
                        trigger_id: *trigger_id,
                        actor: String::new(),
                        reason: "Feed is back".into(),
                        change: [
                            TriggerChange::Enable { resume: None },
                            middle.clone(),
                            TriggerChange::Enable { resume: None },
                        ][index]
                            .clone(),
                    })
                    .collect()
            };
            let administrator = (&roles.context, credentials(&roles.administrator));
            let refused = change_person_triggers::<crate::authorization::models::Action>(
                store,
                administrator,
                &batch(test_case.middle.clone()),
            )
            .await
            .expect("batch");
            let statuses_after_refusal = statuses(store, roles.location_id).await;
            let chosen = TriggerChange::Enable {
                resume: Some(SensorResume::CatchUp),
            };
            let applied = change_person_triggers::<crate::authorization::models::Action>(
                store,
                administrator,
                &batch(chosen),
            )
            .await
            .expect("batch");
            assert_eq!(
                (
                    refused,
                    statuses_after_refusal,
                    applied,
                    statuses(store, roles.location_id).await
                ),
                (
                    TriggerBatchOutcome::ChoiceNeeded(vec![SensorChoiceNeeded {
                        trigger_id: ids[1].1,
                        name: test_case.expected_needed.into(),
                        events: 3,
                        more: false,
                    }]),
                    vec!["paused"; 3],
                    TriggerBatchOutcome::Applied(vec![true; 3]),
                    vec!["running"; 3],
                ),
                "{}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
