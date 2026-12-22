use crate::compiler::main::model_header_single_parsing::parse_one;
use crate::compiler::models::AuthoredValue;
use crate::compiler::tests::helpers::{entry, sinks_header, word};
use crate::compiler::tests::test_types::SinkHeaderTestCase;

#[test]
fn given_sinks_in_a_model_header_when_parsing_then_each_entry_is_a_mapping() {
    let test_cases = [
        SinkHeaderTestCase {
            description: "one sink with its table and write keys",
            header: "sinks ((to serving, table orders_summary, write_strategy replace))",
            expected_value: sinks_header(vec![entry(&[
                ("to", word("serving")),
                ("table", word("orders_summary")),
                ("write_strategy", word("replace")),
            ])]),
            expected_error: None,
        },
        SinkHeaderTestCase {
            description: "two sinks",
            header: "sinks ((to serving), (to archive, table orders_archive))",
            expected_value: sinks_header(vec![
                entry(&[("to", word("serving"))]),
                entry(&[("to", word("archive")), ("table", word("orders_archive"))]),
            ]),
            expected_error: None,
        },
        SinkHeaderTestCase {
            description: "a sink narrowed to listed targets",
            header: "sinks ((to serving, targets (prod, staging)))",
            expected_value: sinks_header(vec![entry(&[
                ("to", word("serving")),
                (
                    "targets",
                    AuthoredValue::List(vec![word("prod"), word("staging")]),
                ),
            ])]),
            expected_error: None,
        },
        SinkHeaderTestCase {
            description: "full_refresh false parses as a boolean",
            header: "sinks ((to crm, write_strategy merge, cursor updated_at, full_refresh false))",
            expected_value: sinks_header(vec![entry(&[
                ("to", word("crm")),
                ("write_strategy", word("merge")),
                ("cursor", word("updated_at")),
                ("full_refresh", AuthoredValue::Boolean(false)),
            ])]),
            expected_error: None,
        },
        SinkHeaderTestCase {
            description: "an empty targets list parses, for the model check to refuse",
            header: "sinks ((to serving, targets ()))",
            expected_value: sinks_header(vec![entry(&[
                ("to", word("serving")),
                ("targets", AuthoredValue::List(Vec::new())),
            ])]),
            expected_error: None,
        },
        SinkHeaderTestCase {
            description: "sinks that is not a parenthesized list is refused",
            header: "sinks serving",
            expected_value: None,
            expected_error: Some(
                "sinks must be a list of sink entries such as sinks ((to serving, table \
                 orders_summary, write_strategy replace)) at position 6",
            ),
        },
        SinkHeaderTestCase {
            description: "a sink entry that is not a mapping is refused",
            header: "sinks (serving)",
            expected_value: None,
            expected_error: Some(
                "sinks must be a list of sink entries such as sinks ((to serving, table \
                 orders_summary, write_strategy replace)) at position 6",
            ),
        },
        SinkHeaderTestCase {
            description: "targets that is not a parenthesized list is refused",
            header: "sinks ((to serving, targets prod))",
            expected_value: None,
            expected_error: Some(
                "targets must be a list of target names such as targets (prod) at position 28",
            ),
        },
    ];

    for test_case in test_cases {
        let (value, _, error) = parse_one(test_case.header);

        assert_eq!(value, test_case.expected_value, "{}", test_case.description);
        assert_eq!(
            error.as_deref(),
            test_case.expected_error,
            "{}",
            test_case.description
        );
    }
}
