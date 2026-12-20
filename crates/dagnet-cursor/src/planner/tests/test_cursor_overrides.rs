use crate::planner::models::CursorOverrides;
use crate::planner::tests::test_types::CursorOverrideTestCase;

#[test]
fn given_typed_overrides_when_resolving_then_each_node_uses_only_its_kind() {
    let test_cases = [
        CursorOverrideTestCase {
            description: "timestamp chooses dates over integer bounds",
            request: CursorOverrides {
                timestamp: (Some("2024-01-01"), Some("2024-02-01")),
                integer: (Some("1000"), Some("2000")),
            },
            kind: Some("timestamp"),
            expected_bounds: ("2024-01-01", "2024-02-01"),
        },
        CursorOverrideTestCase {
            description: "integer chooses both integer bounds",
            request: CursorOverrides {
                timestamp: (Some("2024-01-01"), Some("2024-02-01")),
                integer: (Some("1000"), Some("2000")),
            },
            kind: Some("integer"),
            expected_bounds: ("1000", "2000"),
        },
        CursorOverrideTestCase {
            description: "timestamp ignores integer bounds",
            request: CursorOverrides {
                integer: (Some("1000"), Some("2000")),
                ..Default::default()
            },
            kind: Some("timestamp"),
            expected_bounds: ("generic_start", "generic_end"),
        },
        CursorOverrideTestCase {
            description: "untyped nodes ignore typed bounds",
            request: CursorOverrides {
                timestamp: (Some("2024-01-01"), Some("2024-02-01")),
                ..Default::default()
            },
            kind: None,
            expected_bounds: ("generic_start", "generic_end"),
        },
        CursorOverrideTestCase {
            description: "no overrides preserves both generic bounds",
            request: CursorOverrides::default(),
            kind: Some("timestamp"),
            expected_bounds: ("generic_start", "generic_end"),
        },
        CursorOverrideTestCase {
            description: "integer start leaves generic end alone",
            request: CursorOverrides {
                integer: (Some("1000"), None),
                ..Default::default()
            },
            kind: Some("integer"),
            expected_bounds: ("1000", "generic_end"),
        },
    ];
    for test_case in test_cases {
        let (start, end) = test_case
            .request
            .resolve(test_case.kind, (&"generic_start", &"generic_end"));
        assert_eq!(
            (*start, *end),
            test_case.expected_bounds,
            "{}",
            test_case.description
        );
    }
}
