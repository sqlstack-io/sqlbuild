use crate::argv::constants::{COMMAND_TABLE, DBT_EXECUTION_TABLE};
use crate::argv::tests::test_types::SharedActionTestCase;
use dagnet_commands::argv::main::read_table::read_table;

#[test]
fn given_the_embedded_tables_when_reading_then_every_shared_action_resolves() {
    let test_cases = [
        SharedActionTestCase {
            description: "all commands and their nested parsers",
            table: COMMAND_TABLE,
            expected_program: "sqb",
        },
        SharedActionTestCase {
            description: "dbt execution flags",
            table: DBT_EXECUTION_TABLE,
            expected_program: "sqb dbt {command}",
        },
    ];
    for test_case in test_cases {
        let mut table: serde_json::Value =
            serde_json::from_str(test_case.table).expect(test_case.description);
        assert_eq!(
            read_table(&table).prog,
            test_case.expected_program,
            "{}",
            test_case.description
        );
        table["actions"][0] = serde_json::json!({"shared": "misspelled_action"});
        let failure =
            std::panic::catch_unwind(|| read_table(&table)).expect_err(test_case.description);
        assert_eq!(
            failure.downcast_ref::<String>().map(String::as_str),
            Some("unknown shared action: misspelled_action"),
            "{}",
            test_case.description
        );
    }
}
