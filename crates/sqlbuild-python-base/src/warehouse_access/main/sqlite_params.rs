//! Parameters of history SQL contain no Python-owned values.

use crate::warehouse_access::_helpers::sqlite_connection;
use dagnet_history::execution_history::models::SqlParam;
use pyo3::prelude::PyResult;
use rusqlite::types::Value;

/// Parameters of history SQL contain no Python-owned values.
#[inline]
pub fn sqlite_params(params: &[SqlParam]) -> PyResult<Vec<Value>> {
    sqlite_connection::sqlite_params(params)
}
