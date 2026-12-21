//! The query comparing a scenario's actual output with its expected SQL.

use crate::compiler::_helpers::sql_tests::rendering::{
    ComparedRows, comparison_counts_sql, positional_rows,
};

/// Row counts of one scenario expectation, counting rows of the compared columns read under their names, else of all columns by position.
#[must_use]
pub fn scenario_expected_comparison_sql(
    actual_sql: &str,
    expected_sql: &str,
    (compared_columns, compared_names, dialect): (
        Option<&[String]>,
        Option<&[String]>,
        Option<&str>,
    ),
    set_difference_operator: &str,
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
