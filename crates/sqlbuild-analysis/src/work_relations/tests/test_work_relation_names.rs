//! A build's work relation counts only beside its base relation; reserved artifacts must parse.

use std::collections::HashSet;

use crate::work_relations::main::is_work_relation_name::is_work_relation_name;
use crate::work_relations::tests::test_types::WorkRelationNameTestCase;

#[test]
fn given_listed_relation_when_classifying_then_only_work_relations_beside_their_base_match() {
    let test_cases = [
        WorkRelationNameTestCase {
            description: "staging beside its model",
            name: "orders__staging",
            listed_beside: &["orders"],
            expected_work_relation: true,
        },
        WorkRelationNameTestCase {
            description: "upper-case staging",
            name: "ORDERS__STAGING",
            listed_beside: &["ORDERS"],
            expected_work_relation: true,
        },
        WorkRelationNameTestCase {
            description: "staging alone",
            name: "orders__staging",
            listed_beside: &[],
            expected_work_relation: false,
        },
        WorkRelationNameTestCase {
            description: "staging beside another model",
            name: "orders__staging",
            listed_beside: &["customers"],
            expected_work_relation: false,
        },
        WorkRelationNameTestCase {
            description: "incremental delta",
            name: "orders__delta",
            listed_beside: &["orders"],
            expected_work_relation: true,
        },
        WorkRelationNameTestCase {
            description: "snapshot delta",
            name: "orders__snapshot_delta",
            listed_beside: &["orders"],
            expected_work_relation: true,
        },
        WorkRelationNameTestCase {
            description: "swap staging",
            name: "orders__swap_staging",
            listed_beside: &["orders"],
            expected_work_relation: true,
        },
        WorkRelationNameTestCase {
            description: "type enforcement",
            name: "orders__enforced",
            listed_beside: &["orders"],
            expected_work_relation: true,
        },
        WorkRelationNameTestCase {
            description: "delete and insert staging",
            name: "orders__delete_insert",
            listed_beside: &["orders"],
            expected_work_relation: true,
        },
        WorkRelationNameTestCase {
            description: "type change rebuild",
            name: "orders__sqlbuild_retype",
            listed_beside: &["orders"],
            expected_work_relation: true,
        },
        WorkRelationNameTestCase {
            description: "concurrent microbatch delta",
            name: "orders__delta_0123456789ab",
            listed_beside: &["orders"],
            expected_work_relation: true,
        },
        WorkRelationNameTestCase {
            description: "microbatch delta with a bad identity",
            name: "orders__delta_0123456789xz",
            listed_beside: &["orders"],
            expected_work_relation: false,
        },
        WorkRelationNameTestCase {
            description: "microbatch delta with a short identity",
            name: "orders__delta_abc",
            listed_beside: &["orders"],
            expected_work_relation: false,
        },
        WorkRelationNameTestCase {
            description: "partition rewrite staging",
            name: "orders__sqb_rw_9f2c",
            listed_beside: &["orders"],
            expected_work_relation: true,
        },
        WorkRelationNameTestCase {
            description: "full refresh rebuild",
            name: "__sqb_rebuild__orders",
            listed_beside: &["orders"],
            expected_work_relation: true,
        },
        WorkRelationNameTestCase {
            description: "full refresh previous",
            name: "__SQB_PREV__ORDERS",
            listed_beside: &["orders"],
            expected_work_relation: true,
        },
        WorkRelationNameTestCase {
            description: "table type swap",
            name: "__sqb_type_swap__orders__0123456789ab",
            listed_beside: &["orders"],
            expected_work_relation: true,
        },
        WorkRelationNameTestCase {
            description: "table type swap with a bad digest",
            name: "__sqb_type_swap__orders__xyz",
            listed_beside: &["orders"],
            expected_work_relation: false,
        },
        WorkRelationNameTestCase {
            description: "janitor archive without its model",
            name: "_SQB_ARCHIVE__20260115T123005Z__orders",
            listed_beside: &[],
            expected_work_relation: true,
        },
        WorkRelationNameTestCase {
            description: "janitor archive with an impossible timestamp",
            name: "_SQB_ARCHIVE__20261315T123005Z__orders",
            listed_beside: &["orders"],
            expected_work_relation: false,
        },
        WorkRelationNameTestCase {
            description: "query-diff artifact",
            name: "__sqlbuild_query_diff_20260115T123005Z_0123456789ab_left",
            listed_beside: &[],
            expected_work_relation: true,
        },
        WorkRelationNameTestCase {
            description: "plain model",
            name: "orders",
            listed_beside: &["orders"],
            expected_work_relation: false,
        },
        WorkRelationNameTestCase {
            description: "single underscore",
            name: "orders_staging",
            listed_beside: &["orders"],
            expected_work_relation: false,
        },
        WorkRelationNameTestCase {
            description: "suffix not at the end",
            name: "orders__staging_history",
            listed_beside: &["orders"],
            expected_work_relation: false,
        },
        WorkRelationNameTestCase {
            description: "plural delta",
            name: "orders__deltas",
            listed_beside: &["orders"],
            expected_work_relation: false,
        },
    ];
    for test_case in test_cases {
        let listed: HashSet<String> = test_case
            .listed_beside
            .iter()
            .chain([&test_case.name])
            .map(|listed| listed.to_lowercase())
            .collect();
        assert_eq!(
            is_work_relation_name(test_case.name, &listed),
            test_case.expected_work_relation,
            "{}",
            test_case.description
        );
    }
}
