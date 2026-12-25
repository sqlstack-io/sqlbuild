use crate::sql_tokens::main::stored_alias::stored_alias;
use crate::sql_tokens::tests::test_types::StoredAliasTestCase;

#[test]
fn given_a_model_alias_when_reading_it_in_its_dialect_then_its_own_quotes_are_not_part_of_the_name()
{
    let test_cases = [
        StoredAliasTestCase {
            description: "a BigQuery name in backticks",
            dialect: Some("bigquery"),
            alias: "`large orders`",
            expected_name: Some("large orders"),
        },
        StoredAliasTestCase {
            description: "a Databricks name in backticks keeps its case",
            dialect: Some("databricks"),
            alias: "`Orders`",
            expected_name: Some("Orders"),
        },
        StoredAliasTestCase {
            description: "a doubled backtick inside Databricks quotes is one backtick",
            dialect: Some("databricks"),
            alias: "`a``b`",
            expected_name: Some("a`b"),
        },
        StoredAliasTestCase {
            description: "a backslash-escaped backtick inside BigQuery quotes is one backtick",
            dialect: Some("bigquery"),
            alias: "`a\\`b`",
            expected_name: Some("a`b"),
        },
        StoredAliasTestCase {
            description: "a bare name is already the name",
            dialect: Some("bigquery"),
            alias: "orders",
            expected_name: None,
        },
        StoredAliasTestCase {
            description: "double quotes are a string on BigQuery, refused elsewhere",
            dialect: Some("bigquery"),
            alias: "\"Orders\"",
            expected_name: None,
        },
        StoredAliasTestCase {
            description: "backticks on a dialect that quotes names in double quotes",
            dialect: Some("postgres"),
            alias: "`Orders`",
            expected_name: None,
        },
    ];

    for test_case in test_cases {
        assert_eq!(
            stored_alias(test_case.dialect, test_case.alias).as_deref(),
            test_case.expected_name,
            "{}",
            test_case.description
        );
    }
}
