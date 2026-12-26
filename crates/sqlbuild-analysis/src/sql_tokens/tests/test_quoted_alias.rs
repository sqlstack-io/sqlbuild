use crate::sql_tokens::main::quoted_alias::quoted_alias;
use crate::sql_tokens::tests::test_types::QuotedAliasTestCase;

#[test]
fn given_a_stored_model_alias_when_writing_it_as_sql_then_only_names_sql_cannot_read_bare_are_quoted()
 {
    let test_cases = [
        QuotedAliasTestCase {
            description: "a BigQuery name with a space",
            dialect: Some("bigquery"),
            name: "large orders",
            expected_sql: Some("`large orders`"),
        },
        QuotedAliasTestCase {
            description: "a BigQuery backtick and backslash are escaped with a backslash",
            dialect: Some("bigquery"),
            name: "a`b\\c",
            expected_sql: Some("`a\\`b\\\\c`"),
        },
        QuotedAliasTestCase {
            description: "a Databricks backtick is doubled",
            dialect: Some("databricks"),
            name: "a`b",
            expected_sql: Some("`a``b`"),
        },
        QuotedAliasTestCase {
            description: "a Databricks name with a hyphen",
            dialect: Some("databricks"),
            name: "orders-v1",
            expected_sql: Some("`orders-v1`"),
        },
        QuotedAliasTestCase {
            description: "a bare mixed-case name reads as it is",
            dialect: Some("bigquery"),
            name: "Orders",
            expected_sql: None,
        },
        QuotedAliasTestCase {
            description: "an alias already in backticks stays as written",
            dialect: Some("bigquery"),
            name: "`large orders`",
            expected_sql: None,
        },
        QuotedAliasTestCase {
            description: "a dialect that quotes names in double quotes",
            dialect: Some("postgres"),
            name: "large orders",
            expected_sql: None,
        },
    ];

    for test_case in test_cases {
        assert_eq!(
            quoted_alias(test_case.dialect, test_case.name).as_deref(),
            test_case.expected_sql,
            "{}",
            test_case.description
        );
    }
}
