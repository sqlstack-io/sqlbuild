//! A build's work relation counts only beside its base relation; reserved artifacts must parse.

use std::collections::HashSet;

use crate::work_relations::main::is_work_relation_name::is_work_relation_name;

#[test]
fn given_listed_relation_when_classifying_then_only_work_relations_beside_their_base_match() {
    let test_cases: [(&str, &str, &[&str], bool); 25] = [
        (
            "staging beside its model",
            "orders__staging",
            &["orders"],
            true,
        ),
        ("upper-case staging", "ORDERS__STAGING", &["ORDERS"], true),
        ("staging alone", "orders__staging", &[], false),
        (
            "staging beside another model",
            "orders__staging",
            &["customers"],
            false,
        ),
        ("incremental delta", "orders__delta", &["orders"], true),
        (
            "snapshot delta",
            "orders__snapshot_delta",
            &["orders"],
            true,
        ),
        ("swap staging", "orders__swap_staging", &["orders"], true),
        ("type enforcement", "orders__enforced", &["orders"], true),
        (
            "delete and insert staging",
            "orders__delete_insert",
            &["orders"],
            true,
        ),
        (
            "type change rebuild",
            "orders__sqlbuild_retype",
            &["orders"],
            true,
        ),
        (
            "concurrent microbatch delta",
            "orders__delta_0123456789ab",
            &["orders"],
            true,
        ),
        (
            "microbatch delta with a bad identity",
            "orders__delta_0123456789xz",
            &["orders"],
            false,
        ),
        (
            "microbatch delta with a short identity",
            "orders__delta_abc",
            &["orders"],
            false,
        ),
        (
            "partition rewrite staging",
            "orders__sqb_rw_9f2c",
            &["orders"],
            true,
        ),
        (
            "full refresh rebuild",
            "__sqb_rebuild__orders",
            &["orders"],
            true,
        ),
        (
            "full refresh previous",
            "__SQB_PREV__ORDERS",
            &["orders"],
            true,
        ),
        (
            "table type swap",
            "__sqb_type_swap__orders__0123456789ab",
            &["orders"],
            true,
        ),
        (
            "table type swap with a bad digest",
            "__sqb_type_swap__orders__xyz",
            &["orders"],
            false,
        ),
        (
            "janitor archive without its model",
            "_SQB_ARCHIVE__20260115T123005Z__orders",
            &[],
            true,
        ),
        (
            "janitor archive with an impossible timestamp",
            "_SQB_ARCHIVE__20261315T123005Z__orders",
            &["orders"],
            false,
        ),
        (
            "query-diff artifact",
            "__sqlbuild_query_diff_20260115T123005Z_0123456789ab_left",
            &[],
            true,
        ),
        ("plain model", "orders", &["orders"], false),
        ("single underscore", "orders_staging", &["orders"], false),
        (
            "suffix not at the end",
            "orders__staging_history",
            &["orders"],
            false,
        ),
        ("plural delta", "orders__deltas", &["orders"], false),
    ];
    for (description, name, others, expected) in test_cases {
        let listed: HashSet<String> = others
            .iter()
            .chain([&name])
            .map(|listed| listed.to_lowercase())
            .collect();
        assert_eq!(
            is_work_relation_name(name, &listed),
            expected,
            "{description}"
        );
    }
}
