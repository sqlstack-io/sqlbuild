use crate::sql_tokens::main::alias_problem::alias_problem;
use crate::sql_tokens::tests::test_types::AliasProblemTestCase;
use sqlbuild_model_config::model_validation::models::AliasProblem;

#[test]
fn given_a_model_alias_when_checking_it_in_its_dialect_then_only_names_the_engine_cannot_hold_are_refused()
 {
    let test_cases = [
        AliasProblemTestCase {
            description: "BigQuery reads a double-quoted alias as a string",
            dialect: Some("bigquery"),
            alias: "\"Orders\"",
            expected_problem: Some((
                "alias \"Orders\" is a string in BigQuery SQL, not a quoted name",
                "write the name bare, Orders, or in backticks, `Orders`, the way BigQuery quotes \
                 names",
            )),
        },
        AliasProblemTestCase {
            description: "BigQuery holds a backticked name with a space",
            dialect: Some("bigquery"),
            alias: "`large orders`",
            expected_problem: None,
        },
        AliasProblemTestCase {
            description: "a bare BigQuery alias",
            dialect: Some("bigquery"),
            alias: "Orders",
            expected_problem: None,
        },
        AliasProblemTestCase {
            description: "Databricks reads a double-quoted alias as a string, and names the table it made",
            dialect: Some("databricks"),
            alias: "\"Orders\"",
            expected_problem: Some((
                "alias \"Orders\" is a string in Databricks SQL, not a quoted name",
                "write the name bare, Orders, or in backticks, `Orders`, the way Databricks quotes \
                 names; a build with this alias created a table named \"orders\", quote \
                 characters included, which SQLBuild no longer manages: rename or drop it \
                 yourself",
            )),
        },
        AliasProblemTestCase {
            description: "a double-quoted Databricks name Unity Catalog can't hold made no table",
            dialect: Some("databricks"),
            alias: "\"large orders\"",
            expected_problem: Some((
                "alias \"large orders\" is a string in Databricks SQL, not a quoted name",
                "write the name bare, large orders, or in backticks, `large orders`, the way \
                 Databricks quotes names",
            )),
        },
        AliasProblemTestCase {
            description: "a backticked Databricks name Unity Catalog holds",
            dialect: Some("databricks"),
            alias: "`Orders`",
            expected_problem: None,
        },
        AliasProblemTestCase {
            description: "a backticked Databricks name with a space",
            dialect: Some("databricks"),
            alias: "`large orders`",
            expected_problem: Some((
                "alias `large orders` names a table Unity Catalog cannot hold: names cannot \
                 contain spaces, periods, forward slashes, or control characters",
                "choose a name without them, such as large_orders",
            )),
        },
        AliasProblemTestCase {
            description: "a bare Databricks name with a slash and a period",
            dialect: Some("databricks"),
            alias: "orders/v1.2",
            expected_problem: Some((
                "alias orders/v1.2 names a table Unity Catalog cannot hold: names cannot contain \
                 spaces, periods, forward slashes, or control characters",
                "choose a name without them, such as orders_v1_2",
            )),
        },
        AliasProblemTestCase {
            description: "PostgreSQL reads double quotes as a quoted name",
            dialect: Some("postgres"),
            alias: "\"Orders\"",
            expected_problem: None,
        },
        AliasProblemTestCase {
            description: "no dialect",
            dialect: None,
            alias: "\"Orders\"",
            expected_problem: None,
        },
    ];

    for test_case in test_cases {
        assert_eq!(
            alias_problem(test_case.dialect, test_case.alias),
            test_case
                .expected_problem
                .map(|(message, help)| AliasProblem {
                    message: message.to_owned(),
                    help: help.to_owned(),
                }),
            "{}",
            test_case.description
        );
    }
}
