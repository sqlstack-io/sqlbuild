//! Read the recent executions of every relation in one consumption table.

use crate::consumption::_helpers::ranked_executions::ranked_executions;
use crate::consumption::_helpers::rows_where::rows_where;

/// Every row of the newest `limit` executions per relation, timing each execution by its earliest row.
pub fn recent_executions_sql(qualified_name: &str, limit: usize) -> String {
    rows_where(
        qualified_name,
        &ranked_executions(qualified_name, &format!("<= {limit}")),
    )
}
