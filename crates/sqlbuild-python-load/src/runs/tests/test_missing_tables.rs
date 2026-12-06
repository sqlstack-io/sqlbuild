use sqlload::column_types::models::Warehouse;

use crate::runs::_helpers::tables::missing_tables;
use crate::runs::tests::test_types::MissingTablesTestCase;

#[test]
fn given_a_source_spelling_a_planned_table_otherwise_when_checking_the_plan_then_the_warehouse_decides_if_it_is_that_table()
 {
    let test_cases = [
        MissingTablesTestCase {
            description: "Snowflake folds the unquoted raw_scores SQLLoad plans to RAW_SCORES, the table the source reads",
            warehouse: Some(Warehouse::Snowflake),
            required: "RAW_SCORES",
            planned: &["raw_scores"],
            expected_missing: false,
        },
        MissingTablesTestCase {
            description: "Snowflake: a source reading raw_scores reads the RAW_SCORES SQLLoad loads into",
            warehouse: Some(Warehouse::Snowflake),
            required: "raw_scores",
            planned: &["RAW_SCORES"],
            expected_missing: false,
        },
        MissingTablesTestCase {
            description: "Snowflake keeps the mixed-case Raw_Scores apart from raw_scores, so the source's table isn't planned",
            warehouse: Some(Warehouse::Snowflake),
            required: "Raw_Scores",
            planned: &["raw_scores"],
            expected_missing: true,
        },
        MissingTablesTestCase {
            description: "DuckDB resolves table names ignoring case",
            warehouse: Some(Warehouse::DuckDb),
            required: "RAW_SCORES",
            planned: &["raw_scores"],
            expected_missing: false,
        },
        MissingTablesTestCase {
            description: "Postgres folds the upper-case name to raw_scores",
            warehouse: Some(Warehouse::Postgres),
            required: "RAW_SCORES",
            planned: &["raw_scores"],
            expected_missing: false,
        },
        MissingTablesTestCase {
            description: "BigQuery table names are case-sensitive",
            warehouse: Some(Warehouse::BigQuery),
            required: "RAW_SCORES",
            planned: &["raw_scores"],
            expected_missing: true,
        },
        MissingTablesTestCase {
            description: "a table the plan lacks under any spelling is missing",
            warehouse: Some(Warehouse::Snowflake),
            required: "RAW_REFUNDS",
            planned: &["raw_scores"],
            expected_missing: true,
        },
    ];
    for test_case in test_cases {
        let planned: Vec<String> = test_case
            .planned
            .iter()
            .map(|name| (*name).to_owned())
            .collect();
        let missing = missing_tables(
            &[test_case.required.to_owned()],
            &planned,
            test_case.warehouse,
        );
        assert_eq!(
            !missing.is_empty(),
            test_case.expected_missing,
            "{}: {missing:?}",
            test_case.description
        );
    }
}
