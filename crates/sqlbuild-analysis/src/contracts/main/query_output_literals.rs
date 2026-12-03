//! The constant strings a query writes to each of several output columns.

use crate::contracts::_helpers::enum_literals::{output_literals, parsed_query};

/// For each of `columns`, the constant string literals that fill it in `sql`, in query order; None when `sql` isn't one query under `dialect`.
#[must_use]
pub fn query_output_literals(
    sql: &str,
    dialect: &str,
    columns: &[&str],
) -> Option<Vec<Vec<String>>> {
    let query = parsed_query(sql, dialect)?;
    Some(
        columns
            .iter()
            .map(|column| output_literals(&query, column))
            .collect(),
    )
}
