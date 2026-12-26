use crate::sql_tokens::main::reserves_relation_name::reserves_relation_name;
use crate::sql_tokens::tests::test_types::ReservedWordTestCase;

#[test]
fn given_an_adapter_dialect_name_when_asking_about_a_model_name_then_its_engine_decides_the_quotes()
{
    let test_cases = [
        ReservedWordTestCase {
            description: "DuckDB refuses a join keyword it does not fully reserve",
            dialect: "duckdb",
            word: "inner",
            expected_reserved: true,
        },
        ReservedWordTestCase {
            description: "MotherDuck reads DuckDB's grammar",
            dialect: "motherduck",
            word: "inner",
            expected_reserved: true,
        },
        ReservedWordTestCase {
            description: "an ordinary model name that only starts like a keyword",
            dialect: "duckdb",
            word: "orders",
            expected_reserved: false,
        },
        ReservedWordTestCase {
            description: "PostgreSQL, a clause keyword in capitals",
            dialect: "postgres",
            word: "SELECT",
            expected_reserved: true,
        },
        ReservedWordTestCase {
            description: "SQL Server is named tsql",
            dialect: "tsql",
            word: "left",
            expected_reserved: true,
        },
        ReservedWordTestCase {
            description: "Snowflake refuses its join words as table names",
            dialect: "snowflake",
            word: "lateral",
            expected_reserved: true,
        },
        ReservedWordTestCase {
            description: "SQLite takes its join words as names",
            dialect: "sqlite",
            word: "inner",
            expected_reserved: false,
        },
        ReservedWordTestCase {
            description: "ClickHouse takes any keyword as a name",
            dialect: "clickhouse",
            word: "select",
            expected_reserved: false,
        },
        ReservedWordTestCase {
            description: "a dialect SQLBabel does not parse quotes nothing",
            dialect: "generic",
            word: "select",
            expected_reserved: false,
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            reserves_relation_name(test_case.dialect, test_case.word),
            test_case.expected_reserved,
            "{}",
            test_case.description
        );
    }
}
