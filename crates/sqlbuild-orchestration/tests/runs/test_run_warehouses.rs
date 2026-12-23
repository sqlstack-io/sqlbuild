//! The warehouses a run lists: a request's own warehouse holds it, and otherwise each request's build warehouse is the one its own version published.

use crate::run_core::runs::models::RunKind;
use crate::runs::_helpers::lifecycle::warehouses::run_warehouses;
use crate::runs::models::RunRequest;
use crate::runs::tests::helpers::{published_connection, warehouse_request};
use crate::runs::tests::test_types::RunWarehousesTestCase;
use crate::snapshots::models::{ConnectionDetails, EffectiveWarehouse, WarehouseOrigin};

#[test]
fn given_runs_and_the_versions_they_run_on_when_their_warehouses_are_listed_then_each_comes_from_its_own_request_and_version()
 {
    let test_cases = [
        RunWarehousesTestCase {
            description: "a job run builds on its version's build warehouse",
            session_warehouses: true,
            requests: &[(RunKind::Job, Some("orders_job"), None, Some("TRANSFORM_WH"))],
            expected_warehouses: &[(None, "TRANSFORM_WH", None, WarehouseOrigin::Connection)],
        },
        RunWarehousesTestCase {
            description: "a job's own warehouse name holds its whole run, as the warehouse it means on the version's target",
            session_warehouses: true,
            requests: &[(
                RunKind::Job,
                Some("orders_job"),
                Some("large"),
                Some("TRANSFORM_WH"),
            )],
            expected_warehouses: &[(
                Some("orders_job"),
                "LARGE_WH",
                Some("large"),
                WarehouseOrigin::Job,
            )],
        },
        RunWarehousesTestCase {
            description: "an ad-hoc build's --warehouse name holds its whole run",
            session_warehouses: true,
            requests: &[(RunKind::Adhoc, None, Some("large"), Some("TRANSFORM_WH"))],
            expected_warehouses: &[(None, "LARGE_WH", Some("large"), WarehouseOrigin::Request)],
        },
        RunWarehousesTestCase {
            description: "a value no name of the version matches, as before names, shows as itself",
            session_warehouses: true,
            requests: &[(RunKind::Adhoc, None, Some("ADHOC_WH"), Some("TRANSFORM_WH"))],
            expected_warehouses: &[(None, "ADHOC_WH", None, WarehouseOrigin::Request)],
        },
        RunWarehousesTestCase {
            description: "group members on two versions list each version's build warehouse, once each",
            session_warehouses: true,
            requests: &[
                (RunKind::Job, Some("staging_job"), None, Some("SMALL_WH")),
                (RunKind::Job, Some("customers_job"), None, Some("SMALL_WH")),
                (RunKind::Job, Some("marts_job"), None, Some("LARGE_WH")),
            ],
            expected_warehouses: &[
                (None, "SMALL_WH", None, WarehouseOrigin::Connection),
                (None, "LARGE_WH", None, WarehouseOrigin::Connection),
            ],
        },
        RunWarehousesTestCase {
            description: "a member whose version published no connection lists nothing for it",
            session_warehouses: true,
            requests: &[
                (RunKind::Job, Some("staging_job"), None, None),
                (RunKind::Job, Some("marts_job"), None, Some("LARGE_WH")),
            ],
            expected_warehouses: &[(None, "LARGE_WH", None, WarehouseOrigin::Connection)],
        },
        RunWarehousesTestCase {
            description: "a job naming a warehouse on an adapter without session warehouses lists nothing",
            session_warehouses: false,
            requests: &[(
                RunKind::Job,
                Some("orders_job"),
                Some("large"),
                Some("TRANSFORM_WH"),
            )],
            expected_warehouses: &[],
        },
    ];
    for test_case in test_cases {
        let requests: Vec<RunRequest> = test_case
            .requests
            .iter()
            .map(|(kind, job, own, _)| warehouse_request(*kind, *job, *own))
            .collect();
        let connections: Vec<Option<ConnectionDetails>> = test_case
            .requests
            .iter()
            .map(|(_, _, _, build)| {
                build.map(published_connection).map(|mut details| {
                    details.warehouses.retain(|_| test_case.session_warehouses);
                    details
                })
            })
            .collect();
        let pairs: Vec<(&RunRequest, Option<&ConnectionDetails>)> = requests
            .iter()
            .zip(&connections)
            .map(|(request, details)| (request, details.as_ref()))
            .collect();
        let listed: Vec<EffectiveWarehouse> = run_warehouses(&pairs);
        let actual: Vec<(Option<&str>, &str, Option<&str>, WarehouseOrigin)> = listed
            .iter()
            .map(|w| {
                (
                    w.job.as_deref(),
                    w.warehouse.as_deref().expect("named warehouse"),
                    w.name.as_deref(),
                    w.origin,
                )
            })
            .collect();
        assert_eq!(
            actual.as_slice(),
            test_case.expected_warehouses,
            "{}",
            test_case.description
        );
    }
}
