//! The query comparing a scenario's actual output with its expected SQL.

use crate::compiler::_helpers::sql_tests::rendering::{
    ComparedRows, comparison_counts_sql, positional_rows,
};

/// Row counts of one scenario expectation: a multiset over the compared columns, named
/// `compared_names` and read through `compared_columns`, else over all columns by position.
#[must_use]
pub fn scenario_expected_comparison_sql(
    (actual_sql, expected_sql): (&str, &str),
    compared_columns: Option<&[String]>,
    compared_names: Option<&[String]>,
    set_difference_operator: &str,
    dialect: Option<&str>,
) -> String {
    let compared = match compared_columns {
        Some(columns) => ComparedRows::of(compared_names.unwrap_or(columns), columns),
        None => positional_rows(expected_sql, dialect),
    };
    format!(
        "WITH __actual AS ({actual_sql}), __expected AS ({expected_sql}) SELECT {}",
        comparison_counts_sql(
            ("__actual", "__expected"),
            &compared,
            set_difference_operator,
        )
    )
}
