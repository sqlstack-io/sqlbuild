//! Select every consumption column of the rows that meet a condition.

use crate::consumption::constants::CONSUMPTION_COLUMN_TYPES;

/// `SELECT` of every consumption column from `qualified_name` where `condition` holds.
pub(crate) fn rows_where(qualified_name: &str, condition: &str) -> String {
    let columns: Vec<&str> = CONSUMPTION_COLUMN_TYPES
        .iter()
        .map(|(column, _)| *column)
        .collect();
    format!(
        "SELECT {columns} FROM {qualified_name} WHERE {condition}",
        columns = columns.join(", "),
    )
}
