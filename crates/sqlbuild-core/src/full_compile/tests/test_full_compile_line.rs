use crate::full_compile::constants::{
    EDIT_DOES_NOT_PARSE, PROJECT_FILE_CHANGED, REPORTS_DIFFER, STORED_REPORT_CHANGED,
    TOO_MANY_MODELS,
};
use crate::full_compile::main::full_compile_line::full_compile_line;
use crate::full_compile::models::FullCompile;
use crate::full_compile::tests::helpers::edited;
use crate::full_compile::tests::test_types::LineTestCase;

#[test]
fn given_full_compile_reason_when_printed_then_expected_reasons_are_plain_and_others_warn() {
    let test_cases = [
        LineTestCase {
            description: "an expected reason with a path detail names the path in its text",
            full: FullCompile {
                reason: PROJECT_FILE_CHANGED,
                detail: Some("sqlbuild_project.toml".to_owned()),
            },
            edited: edited(1),
            expected_line: "Full compile: sqlbuild_project.toml changed",
        },
        LineTestCase {
            description: "an expected reason without a detail is its text",
            full: FullCompile {
                reason: TOO_MANY_MODELS,
                detail: None,
            },
            edited: edited(2),
            expected_line: "Full compile: too many models would compile again",
        },
        LineTestCase {
            description: "an unexpected reason warns and names the edited file",
            full: FullCompile {
                reason: STORED_REPORT_CHANGED,
                detail: None,
            },
            edited: edited(1),
            expected_line: "Warning: full compile after editing sql/models/orders_1.sql: the stored report changed",
        },
        LineTestCase {
            description: "a detail without a place in the text follows it",
            full: FullCompile {
                reason: REPORTS_DIFFER,
                detail: Some("the reports' version differ".to_owned()),
            },
            edited: edited(4),
            expected_line: "Warning: full compile after editing sql/models/orders_1.sql, sql/models/orders_2.sql, sql/models/orders_3.sql and 1 other file: the reports do not line up: the reports' version differ",
        },
        LineTestCase {
            description: "many edited files are counted past the first three",
            full: FullCompile {
                reason: STORED_REPORT_CHANGED,
                detail: None,
            },
            edited: edited(6),
            expected_line: "Warning: full compile after editing sql/models/orders_1.sql, sql/models/orders_2.sql, sql/models/orders_3.sql and 3 other files: the stored report changed",
        },
        LineTestCase {
            description: "an unexpected reason before the edited files are known warns without them",
            full: FullCompile {
                reason: STORED_REPORT_CHANGED,
                detail: None,
            },
            edited: Vec::new(),
            expected_line: "Warning: full compile: the stored report changed",
        },
        LineTestCase {
            description: "a placeholder takes the detail in place",
            full: FullCompile {
                reason: EDIT_DOES_NOT_PARSE,
                detail: Some("sql/models/orders_1.sql".to_owned()),
            },
            edited: edited(1),
            expected_line: "Full compile: sql/models/orders_1.sql does not parse",
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            full_compile_line(&test_case.full, &test_case.edited),
            test_case.expected_line,
            "{}",
            test_case.description
        );
    }
}
