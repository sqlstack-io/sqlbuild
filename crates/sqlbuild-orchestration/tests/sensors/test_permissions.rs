//! A sensor change needs its permission on every node of the sensor's target: toggle for pause, reset_cursor for reset and skip, and both to turn it on skipping what it missed.

use crate::declarations::models::TriggerRecord;
use serde_json::json;

use crate::authorization::models::Action;
use crate::authorization::tests::role_helpers::{
    SUPPORT_ROLE, credentials, orders_grant, role_fixture,
};
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::sensors::models::SensorDefinition;
use crate::sensors::tests::helpers::{change, member_sensor_change, snapshot};
use crate::sensors::tests::test_types::SensorPermissionTestCase;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::declarations::main::list_triggers::list_triggers;
use dagnet_server::scheduler::models::SensorResume;
use dagnet_server::scheduler::models::TriggerChange;
use dagnet_server::sensors::main::read_person_sensor::read_person_sensor;

const ALL_NODES: &[&str] = &["customers", "inventory", "orders", "products"];

#[test]
fn given_a_member_with_some_permissions_when_changing_a_sensor_then_each_change_needs_its_permission_on_the_whole_target()
 {
    let test_cases = [
        SensorPermissionTestCase {
            description: "SQLite: both permissions on part of the target allow nothing",
            backend: Backend::Sqlite,
            permissions: &["view", "trigger.toggle", "sensor.reset_cursor"],
            nodes: &["orders"],
            expected_outcomes: [
                Err(
                    "missing trigger.toggle permission for this target; granted by roles: operator, developer, admin",
                ),
                Err(
                    "missing sensor.reset_cursor permission for this target; granted by roles: admin",
                ),
                Err(
                    "missing sensor.reset_cursor permission for this target; granted by roles: admin",
                ),
                Err(
                    "missing trigger.toggle permission for this target; granted by roles: operator, developer, admin",
                ),
            ],
            expected_can_skip: None,
        },
        SensorPermissionTestCase {
            description: "PostgreSQL: toggle on the whole target pauses but neither resets, skips, nor turns it on skipping what it missed",
            backend: Backend::Postgres,
            permissions: &["view", "trigger.toggle"],
            nodes: ALL_NODES,
            expected_outcomes: [
                Ok(true),
                Err(
                    "missing sensor.reset_cursor permission for this target; granted by roles: admin",
                ),
                Err(
                    "missing sensor.reset_cursor permission for this target; granted by roles: admin",
                ),
                Err(
                    "missing sensor.reset_cursor permission for this target; granted by roles: admin",
                ),
            ],
            expected_can_skip: Some(false),
        },
        SensorPermissionTestCase {
            description: "SQLite: reset_cursor on the whole target resets and reaches the skip's own checks",
            backend: Backend::Sqlite,
            permissions: &["view", "sensor.reset_cursor"],
            nodes: ALL_NODES,
            expected_outcomes: [
                Err(
                    "missing trigger.toggle permission for this target; granted by roles: operator, developer, admin",
                ),
                Ok(true),
                Err("invalid control-plane data: the sensor hasn't been called with an event yet"),
                Err(
                    "missing trigger.toggle permission for this target; granted by roles: operator, developer, admin",
                ),
            ],
            expected_can_skip: Some(false),
        },
        SensorPermissionTestCase {
            description: "PostgreSQL: both permissions on the whole target turn it on skipping what it missed",
            backend: Backend::Postgres,
            permissions: &["view", "trigger.toggle", "sensor.reset_cursor"],
            nodes: ALL_NODES,
            expected_outcomes: [
                Ok(true),
                Ok(true),
                Err("invalid control-plane data: the sensor hasn't been called with an event yet"),
                Ok(true),
            ],
            expected_can_skip: Some(true),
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
                    "grants": [orders_grant(json!(test_case.permissions), test_case.nodes)]}}),
            );
            publish_snapshot(store, &input).await.expect("publish");
            let trigger = list_triggers::<TriggerRecord>(store, roles.location_id, "development")
                .await
                .expect("triggers")
                .remove(0);
            let mut outcomes = Vec::new();
            for change in [
                TriggerChange::Pause,
                TriggerChange::ResetCursor,
                TriggerChange::SkipEvent {
                    event: "platform:stuck".into(),
                },
                TriggerChange::Enable {
                    resume: Some(SensorResume::Skip),
                },
            ] {
                outcomes.push(
                    member_sensor_change(
                        store,
                        (&roles.context, credentials(&roles.member)),
                        trigger.trigger_id,
                        change,
                    )
                    .await,
                );
            }
            change(store, trigger.trigger_id, TriggerChange::Pause).await;
            let can_skip = read_person_sensor::<Action, SensorDefinition>(
                store,
                (&roles.context, credentials(&roles.member)),
                ((roles.location_id, "development"), (trigger.trigger_id, 10)),
                DefaultRole::None,
            )
            .await
            .ok()
            .flatten()
            .and_then(|sensor| sensor.paused)
            .map(|paused| paused.can_skip);
            assert_eq!(
                (outcomes, can_skip),
                (
                    test_case
                        .expected_outcomes
                        .map(|expected| expected.map_err(str::to_owned))
                        .to_vec(),
                    test_case.expected_can_skip
                ),
                "{}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
