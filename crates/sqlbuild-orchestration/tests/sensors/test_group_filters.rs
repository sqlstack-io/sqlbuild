//! A group's run events fire for a full run and a rerun of what a run left unfinished; a filtered run fires only sensors that ask for it.

use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::json;
use uuid::Uuid;

use crate::credentials::tests::location_helpers::create_location;
use crate::declarations::main::list_triggers::list_triggers;
use crate::runs::models::{NodeOutcome, RunOutcome};
use crate::runs::tests::group_filter_helpers::{
    publish_filter_group, request_filtered_group, run_group_rounds,
};
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::sensors::tests::helpers::evaluate_sensors;
use crate::sensors::tests::test_types::GroupScopeSensorTestCase;
use crate::store::main::migrate_store::migrate_store;
use crate::store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::store::tests::store_test_types::Backend;

#[test]
fn given_sensors_on_a_groups_success_when_its_failures_rerun_and_a_filter_run_succeed_then_the_rerun_fires_and_the_filter_only_where_asked()
 {
    let test_cases = [
        GroupScopeSensorTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_after_rerun: (1, 0),
            expected_after_filter: (1, 1),
        },
        GroupScopeSensorTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_after_rerun: (1, 0),
            expected_after_filter: (1, 1),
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
            let sensor = |scopes: Option<&[&str]>| {
                let mut when = json!({"kind": "run_event", "job_key": "filter_job_group", "kinds": ["success"]});
                when["scopes"] = json!(scopes);
                json!({
                    "description": "Report when the group succeeds", "function": "start_report_job",
                    "code_hash": "v1", "timeout_seconds": 60, "when": when, "minimum_interval_seconds": 1
                })
            };
            publish_filter_group(
                store,
                location,
                json!({
                    "group_success": sensor(None),
                    "filtered_success": sensor(Some(&["filtered"])),
                }),
            )
            .await;
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let triggers = list_triggers(store, location, "development")
                .await
                .expect("triggers");
            let mut fired: BTreeMap<String, usize> = BTreeMap::new();
            let evaluate = async |fired: &mut BTreeMap<String, usize>| {
                tokio::time::sleep(Duration::from_millis(1100)).await;
                for (name, count) in evaluate_sensors(store, &lease, &triggers).await {
                    *fired.entry(name).or_default() += count;
                }
                fired.clone()
            };
            let failed = Uuid::now_v7();
            request_filtered_group(store, (location, failed), (&[], &[]))
                .await
                .expect("request the whole group");
            run_group_rounds(
                store,
                (&lease, location),
                &BTreeMap::from([("job_b", (NodeOutcome::Failed, RunOutcome::Failed))]),
            )
            .await;
            request_filtered_group(
                store,
                (location, Uuid::now_v7()),
                (&[format!("failed:{failed}+,run:{failed}").as_str()], &[]),
            )
            .await
            .expect("rerun what didn't succeed");
            run_group_rounds(store, (&lease, location), &BTreeMap::new()).await;
            let after_rerun = evaluate(&mut fired).await;
            request_filtered_group(store, (location, Uuid::now_v7()), (&["products"], &[]))
                .await
                .expect("run a filter of the group");
            run_group_rounds(store, (&lease, location), &BTreeMap::new()).await;
            let after_filter = evaluate(&mut fired).await;
            let count = |fired: &BTreeMap<String, usize>, name: &str| {
                fired.get(name).copied().unwrap_or_default()
            };
            assert_eq!(
                (
                    count(&after_rerun, "group_success"),
                    count(&after_rerun, "filtered_success")
                ),
                test_case.expected_after_rerun,
                "{}: the rerun of what failed finishes the group's work, so its success fires",
                test_case.description
            );
            assert_eq!(
                (
                    count(&after_filter, "group_success"),
                    count(&after_filter, "filtered_success")
                ),
                test_case.expected_after_filter,
                "{}: a filtered run fires only the sensor that asks for filtered runs",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
