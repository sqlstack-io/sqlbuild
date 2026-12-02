//! The warehouses a run lists: a request's own warehouse holds it, and otherwise each request's build warehouse is the one its own version published.

use std::collections::BTreeMap;

use serde_json::json;
use uuid::Uuid;

use crate::runs::_helpers::lifecycle::warehouses::run_warehouses;
use crate::runs::models::{RunKind, RunRequest};
use crate::runs::tests::test_types::RunWarehousesTestCase;
use crate::snapshots::models::{ConnectionDetails, EffectiveWarehouse, WarehouseOrigin};

fn request(kind: RunKind, job: Option<&str>, own: Option<&str>) -> RunRequest {
    let run_id = Uuid::now_v7();
    let settings: BTreeMap<String, serde_json::Value> = own
        .map(|warehouse| ("warehouse".to_owned(), json!(warehouse)))
        .into_iter()
        .collect();
    serde_json::from_value(json!({
        "run_id": run_id, "location_id": Uuid::now_v7(), "target": "production", "snapshot_id": Uuid::now_v7(),
        "image_id": null, "kind": kind, "origin": "manual", "job_key": job, "parent_run_id": null,
        "root_run_id": run_id, "trigger_id": null, "tick_id": null, "rerun_of_run_id": null,
        "requested_by": "test-operator", "priority": 0, "selection": [], "write_set": [], "settings": settings,
    }))
    .expect("run request")
}

fn connection(build: &str) -> ConnectionDetails {
    serde_json::from_value(json!({
        "adapter": "snowflake", "account": null, "host": null, "user": null, "role": null, "warehouse": build,
        "database": null, "auth_method": null,
        "warehouses": [{ "group": "build", "job": null, "warehouse": build, "origin": "connection", "setting": "warehouse", "environment": ["SNOWFLAKE_WAREHOUSE"] }],
    }))
    .expect("connection")
}

#[test]
fn given_runs_and_the_versions_they_run_on_when_their_warehouses_are_listed_then_each_comes_from_its_own_request_and_version()
 {
    let test_cases = [
        RunWarehousesTestCase {
            description: "a job run builds on its version's build warehouse",
            requests: &[(RunKind::Job, Some("orders_job"), None, Some("TRANSFORM_WH"))],
            expected: &[(None, "TRANSFORM_WH", WarehouseOrigin::Connection)],
        },
        RunWarehousesTestCase {
            description: "a job's own warehouse holds its whole run",
            requests: &[(
                RunKind::Job,
                Some("orders_job"),
                Some("LARGE_WH"),
                Some("TRANSFORM_WH"),
            )],
            expected: &[(Some("orders_job"), "LARGE_WH", WarehouseOrigin::Job)],
        },
        RunWarehousesTestCase {
            description: "an ad-hoc build's --warehouse holds its whole run",
            requests: &[(RunKind::Adhoc, None, Some("ADHOC_WH"), Some("TRANSFORM_WH"))],
            expected: &[(None, "ADHOC_WH", WarehouseOrigin::Request)],
        },
        RunWarehousesTestCase {
            description: "group members on two versions list each version's build warehouse, once each",
            requests: &[
                (RunKind::Job, Some("staging_job"), None, Some("SMALL_WH")),
                (RunKind::Job, Some("customers_job"), None, Some("SMALL_WH")),
                (RunKind::Job, Some("marts_job"), None, Some("LARGE_WH")),
            ],
            expected: &[
                (None, "SMALL_WH", WarehouseOrigin::Connection),
                (None, "LARGE_WH", WarehouseOrigin::Connection),
            ],
        },
        RunWarehousesTestCase {
            description: "a member whose version published no connection lists nothing for it",
            requests: &[
                (RunKind::Job, Some("staging_job"), None, None),
                (RunKind::Job, Some("marts_job"), None, Some("LARGE_WH")),
            ],
            expected: &[(None, "LARGE_WH", WarehouseOrigin::Connection)],
        },
    ];
    for test_case in test_cases {
        let requests: Vec<RunRequest> = test_case
            .requests
            .iter()
            .map(|(kind, job, own, _)| request(*kind, *job, *own))
            .collect();
        let connections: Vec<Option<ConnectionDetails>> = test_case
            .requests
            .iter()
            .map(|(_, _, _, build)| build.map(connection))
            .collect();
        let pairs: Vec<(&RunRequest, Option<&ConnectionDetails>)> = requests
            .iter()
            .zip(&connections)
            .map(|(request, details)| (request, details.as_ref()))
            .collect();
        let listed: Vec<EffectiveWarehouse> = run_warehouses(&pairs);
        let actual: Vec<(Option<&str>, &str, WarehouseOrigin)> = listed
            .iter()
            .map(|w| {
                (
                    w.job.as_deref(),
                    w.warehouse.as_deref().expect("named warehouse"),
                    w.origin,
                )
            })
            .collect();
        assert_eq!(
            actual.as_slice(),
            test_case.expected,
            "{}",
            test_case.description
        );
    }
}
