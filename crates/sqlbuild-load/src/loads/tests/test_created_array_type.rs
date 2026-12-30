use sqlload::column_types::models::Warehouse;

use crate::loads::main::created_array_type::created_array_type;
use crate::loads::tests::test_types::CreatedArrayTypeTestCase;

#[test]
fn given_a_declared_type_when_analysing_a_column_sqlload_creates_then_logical_arrays_read_as_the_created_type()
 {
    let test_cases = [
        CreatedArrayTypeTestCase {
            description: "Snowflake holds a float list in one untyped ARRAY",
            warehouse: Warehouse::Snowflake,
            declared: "array(float)",
            expected_created: Some("ARRAY"),
        },
        CreatedArrayTypeTestCase {
            description: "DuckDB holds it as a list of doubles",
            warehouse: Warehouse::DuckDb,
            declared: "array(float)",
            expected_created: Some("DOUBLE[]"),
        },
        CreatedArrayTypeTestCase {
            description: "Databricks holds it as an array of doubles",
            warehouse: Warehouse::Databricks,
            declared: "array(float)",
            expected_created: Some("ARRAY<DOUBLE>"),
        },
        CreatedArrayTypeTestCase {
            description: "BigQuery holds it as an array of FLOAT64",
            warehouse: Warehouse::BigQuery,
            declared: "array(float)",
            expected_created: Some("ARRAY<FLOAT64>"),
        },
        CreatedArrayTypeTestCase {
            description: "Postgres holds it as a double precision array",
            warehouse: Warehouse::Postgres,
            declared: "array(float)",
            expected_created: Some("double precision[]"),
        },
        CreatedArrayTypeTestCase {
            description: "ClickHouse holds it as an array of nullable doubles",
            warehouse: Warehouse::ClickHouse,
            declared: "array(float)",
            expected_created: Some("Array(Nullable(Float64))"),
        },
        CreatedArrayTypeTestCase {
            description: "a scalar logical type is analysed as declared",
            warehouse: Warehouse::Snowflake,
            declared: "int",
            expected_created: None,
        },
        CreatedArrayTypeTestCase {
            description: "json is analysed as declared",
            warehouse: Warehouse::DuckDb,
            declared: "json",
            expected_created: None,
        },
        CreatedArrayTypeTestCase {
            description: "a native ARRAY pin is the warehouse's own type already",
            warehouse: Warehouse::Snowflake,
            declared: "native(\"ARRAY\")",
            expected_created: None,
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            created_array_type(test_case.declared, test_case.warehouse).as_deref(),
            test_case.expected_created,
            "{}",
            test_case.description
        );
    }
}
