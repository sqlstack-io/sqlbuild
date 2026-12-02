//! Read named executions from one consumption table.

use crate::consumption::_helpers::rows_where::rows_where;
use crate::state_tables::main::text_literals::text_literals;

/// Every row of the executions in `execution_ids`, which must be non-empty.
pub fn executions_by_id_sql(qualified_name: &str, execution_ids: &[&str]) -> String {
    rows_where(
        qualified_name,
        &format!("execution_id IN ({})", text_literals(execution_ids)),
    )
}
