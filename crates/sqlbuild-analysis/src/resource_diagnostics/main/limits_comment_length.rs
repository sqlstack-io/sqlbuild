//! Whether an adapter limits how long a comment it keeps can be.

use crate::resource_diagnostics::constants::{BIGQUERY_ADAPTER, SQLSERVER_ADAPTER};

/// Whether `adapter` refuses comments over a length, so descriptions must be checked against it.
#[must_use]
pub fn limits_comment_length(adapter: &str) -> bool {
    adapter == BIGQUERY_ADAPTER || adapter == SQLSERVER_ADAPTER
}
