use std::collections::{BTreeMap, BTreeSet};

use serde_json::json;
use uuid::Uuid;

use crate::declarations::main::definitions::snapshot_definitions::snapshot_definitions;
use crate::declarations::main::groups::group_wait_reasons::group_wait_reasons;
use crate::declarations::types::JobDefinition;
use crate::runs::tests::helpers::snapshot;
use crate::runs::tests::test_types::{DeclarationCheckTestCase, WaitReasonTestCase};
use dagnet_store::store::errors::ControlError;

#[test]
fn given_group_members_when_publishing_then_each_wait_has_its_node_level_reasons() {
    let test_cases = [WaitReasonTestCase {
        description: "through a node no member selects, and never through another member's node",
        deps: &[
            ("products", &["orders"]),
            ("customers", &["products"]),
            ("inventory", &["customers"]),
        ],
        jobs: json!({
            "load_orders": {"description": "Orders", "selection": ["orders"]},
            "build_customers": {"description": "Customers", "selection": ["customers"]},
            "build_inventory": {"description": "Inventory", "selection": ["inventory"]},
        }),
        waits: json!({
            "load_orders": [],
            "build_customers": ["load_orders"],
            "build_inventory": ["build_customers", "load_orders"],
        }),
        expected_reasons: json!({
            "build_customers": [
                {"upstream_job": "load_orders", "from_node": "orders", "to_node": "customers"}],
            "build_inventory": [
                {"upstream_job": "build_customers", "from_node": "customers", "to_node": "inventory"}],
        }),
    }];
    for test_case in test_cases {
        let mut input = snapshot(Uuid::nil());
        for (node, upstream) in test_case.deps {
            input.nodes.get_mut(*node).expect("node").definition["deps"] = json!(upstream);
        }
        let jobs: BTreeMap<String, JobDefinition> =
            serde_json::from_value(test_case.jobs).expect("jobs");
        let waits: BTreeMap<String, BTreeSet<String>> =
            serde_json::from_value(test_case.waits).expect("waits");
        assert_eq!(
            json!(group_wait_reasons(&input, &jobs, &waits)),
            test_case.expected_reasons,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_invalid_limits_or_reasons_when_publishing_then_the_snapshot_is_refused() {
    let test_cases = [
        DeclarationCheckTestCase {
            description: "an amount above its job concurrency limit",
            jobs: json!({"orders": {"description": "Orders", "selection": ["orders"],
                "job_concurrency_limits": {"warehouse": {"amount": 2, "limit": 1}}}}),
            groups: json!({}),
            expected_error: "orders takes more slots under job concurrency limit warehouse than its limit",
        },
        DeclarationCheckTestCase {
            description: "one group with two limits",
            jobs: json!({
                "orders": {"description": "Orders", "selection": ["orders"],
                    "job_concurrency_limits": {"warehouse": {"amount": 1, "limit": 1}}},
                "customers": {"description": "Customers", "selection": ["customers"],
                    "job_concurrency_limits": {"warehouse": {"amount": 1, "limit": 2}}},
            }),
            groups: json!({}),
            expected_error: "job concurrency limit warehouse has conflicting values",
        },
        DeclarationCheckTestCase {
            description: "a job taking limits under their old name",
            jobs: json!({"orders": {"description": "Orders", "selection": ["orders"],
                "pools": {"warehouse": {"amount": 1, "limit": 1}}}}),
            groups: json!({}),
            expected_error: "Unknown field `jobs.orders.pools`. Use `job_concurrency_limits` instead.",
        },
        DeclarationCheckTestCase {
            description: "a group taking limits under their old name",
            jobs: json!({"orders": {"description": "Orders", "selection": ["orders"]}}),
            groups: json!({"daily": {"description": "Daily", "selection": ["orders"],
                "jobs": {"orders": []}, "pools": {"warehouse": {"amount": 1, "limit": 1}}}}),
            expected_error: "Unknown field `groups.daily.pools`. Use `job_concurrency_limits` instead.",
        },
        DeclarationCheckTestCase {
            description: "a wait reason naming a node outside the snapshot",
            jobs: json!({
                "orders": {"description": "Orders", "selection": ["orders"]},
                "customers": {"description": "Customers", "selection": ["customers"]},
            }),
            groups: json!({"daily": {"description": "Daily", "selection": ["customers", "orders"],
                "jobs": {"orders": [], "customers": []},
                "wait_reasons": {"customers": [
                    {"upstream_job": "orders", "from_node": "returns", "to_node": "customers"}]}}}),
            expected_error: "group daily has wait reasons outside its members' waits or the snapshot",
        },
        DeclarationCheckTestCase {
            description: "a start_by that is no time of day",
            jobs: json!({
                "orders": {"description": "Orders", "selection": ["orders"]},
                "customers": {"description": "Customers", "selection": ["customers"]},
            }),
            groups: json!({"daily": {"description": "Daily", "selection": ["customers", "orders"],
                "jobs": {"orders": [], "customers": []}, "dependency_failure": {"customers": "run"},
                "start_by": {"customers": {"time": "6am", "timezone": "UTC"}}}}),
            expected_error: "group daily: start_by of customers needs on_failure = \"run\" and a time of day as HH:MM in an IANA time zone",
        },
        DeclarationCheckTestCase {
            description: "a start_by in an unknown zone",
            jobs: json!({
                "orders": {"description": "Orders", "selection": ["orders"]},
                "customers": {"description": "Customers", "selection": ["customers"]},
            }),
            groups: json!({"daily": {"description": "Daily", "selection": ["customers", "orders"],
                "jobs": {"orders": [], "customers": []}, "dependency_failure": {"customers": "run"},
                "start_by": {"customers": {"time": "06:00", "timezone": "Mars/Olympus"}}}}),
            expected_error: "group daily: start_by of customers needs on_failure = \"run\" and a time of day as HH:MM in an IANA time zone",
        },
        DeclarationCheckTestCase {
            description: "a start_by on a member that waits out failures",
            jobs: json!({
                "orders": {"description": "Orders", "selection": ["orders"]},
                "customers": {"description": "Customers", "selection": ["customers"]},
            }),
            groups: json!({"daily": {"description": "Daily", "selection": ["customers", "orders"],
                "jobs": {"orders": [], "customers": []}, "start_by": {"customers": {"time": "06:00", "timezone": "UTC"}}}}),
            expected_error: "group daily: start_by of customers needs on_failure = \"run\" and a time of day as HH:MM in an IANA time zone",
        },
        DeclarationCheckTestCase {
            description: "a start_by on a job outside the group",
            jobs: json!({
                "orders": {"description": "Orders", "selection": ["orders"]},
                "customers": {"description": "Customers", "selection": ["customers"]},
            }),
            groups: json!({"daily": {"description": "Daily", "selection": ["customers", "orders"],
                "jobs": {"orders": [], "customers": []}, "dependency_failure": {"customers": "run"},
                "start_by": {"returns": {"time": "06:00", "timezone": "UTC"}}}}),
            expected_error: "group daily: start_by of returns needs on_failure = \"run\" and a time of day as HH:MM in an IANA time zone",
        },
    ];
    for test_case in test_cases {
        let mut input = snapshot(Uuid::nil());
        input.documents.insert("jobs".into(), test_case.jobs);
        input.documents.insert("groups".into(), test_case.groups);
        let refused = snapshot_definitions(&input).map(|_| ());
        assert!(
            matches!(&refused, Err(ControlError::Invalid(message)) if message == test_case.expected_error),
            "{}: {refused:?}",
            test_case.description
        );
    }
}
