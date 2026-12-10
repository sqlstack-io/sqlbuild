use crate::query_tags::main::query_tag_problem::query_tag_problem;
use crate::query_tags::tests::test_types::QueryTagProblemTestCase;

#[test]
fn given_query_tag_text_when_checking_then_only_text_a_warehouse_refuses_or_cuts_is_a_problem() {
    let test_cases = [
        QueryTagProblemTestCase {
            description: "plain text on Snowflake",
            text: "Finance Team".to_owned(),
            adapter: Some("snowflake"),
            expected_problem: false,
        },
        QueryTagProblemTestCase {
            description: "blank text",
            text: "  ".to_owned(),
            adapter: Some("snowflake"),
            expected_problem: true,
        },
        QueryTagProblemTestCase {
            description: "exactly 128 characters",
            text: "x".repeat(128),
            adapter: Some("databricks"),
            expected_problem: false,
        },
        QueryTagProblemTestCase {
            description: "129 characters",
            text: "x".repeat(129),
            adapter: Some("databricks"),
            expected_problem: true,
        },
        QueryTagProblemTestCase {
            description: "a BigQuery label value",
            text: "finance-team_2".to_owned(),
            adapter: Some("bigquery"),
            expected_problem: false,
        },
        QueryTagProblemTestCase {
            description: "uppercase on BigQuery",
            text: "Finance".to_owned(),
            adapter: Some("bigquery"),
            expected_problem: true,
        },
        QueryTagProblemTestCase {
            description: "a non-ASCII lowercase letter on BigQuery",
            text: "café".to_owned(),
            adapter: Some("bigquery"),
            expected_problem: true,
        },
        QueryTagProblemTestCase {
            description: "a non-ASCII lowercase letter on Snowflake",
            text: "café".to_owned(),
            adapter: Some("snowflake"),
            expected_problem: false,
        },
        QueryTagProblemTestCase {
            description: "64 characters on BigQuery",
            text: "x".repeat(64),
            adapter: Some("bigquery"),
            expected_problem: true,
        },
        QueryTagProblemTestCase {
            description: "uppercase where the adapter is unknown",
            text: "Finance".to_owned(),
            adapter: None,
            expected_problem: false,
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            query_tag_problem(&test_case.text, test_case.adapter).is_some(),
            test_case.expected_problem,
            "{}",
            test_case.description
        );
    }
}
