//! Work relation names are recognised in any case; project relations that merely resemble them are not.

use crate::work_relations::main::is_work_relation_name::is_work_relation_name;

#[test]
fn given_relation_name_when_classifying_then_only_work_relations_match() {
    let test_cases: [(&str, &str, bool); 16] = [
        ("table staging", "orders__staging", true),
        ("upper-case staging", "ORDERS__STAGING", true),
        ("incremental delta", "orders__delta", true),
        (
            "concurrent microbatch delta",
            "orders__delta_0123456789ab",
            true,
        ),
        ("snapshot delta", "orders__snapshot_delta", true),
        ("swap staging", "orders__swap_staging", true),
        ("type enforcement", "orders__enforced", true),
        ("partition rewrite staging", "orders__sqb_rw_9f2c", true),
        (
            "janitor archive",
            "_SQB_ARCHIVE__20260115T123005Z__orders",
            true,
        ),
        (
            "query-diff artifact",
            "__sqlbuild_query_diff_left_0123456789ab",
            true,
        ),
        ("plain model", "orders", false),
        ("single underscore", "orders_staging", false),
        ("suffix not at the end", "orders__staging_history", false),
        ("plural delta", "orders__deltas", false),
        ("short batch identity", "orders__delta_abc", false),
        ("non-hex batch identity", "orders__delta_0123456789xz", false),
    ];
    for (description, name, expected) in test_cases {
        assert_eq!(is_work_relation_name(name), expected, "{description}");
    }
}
