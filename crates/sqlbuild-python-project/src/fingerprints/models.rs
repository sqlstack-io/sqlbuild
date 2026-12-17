//! The arguments of one latest-fingerprint read.

use pyo3::prelude::{Bound, PyAny};

/// One latest-fingerprint read. The arguments read only once the table is known to exist stay
/// optional, so a read of a missing table needs none of them.
pub struct LatestFingerprintRead<'py> {
    pub database: Bound<'py, PyAny>,
    pub schema: Bound<'py, PyAny>,
    pub render_qualified_name: Bound<'py, PyAny>,
    pub table_exists: Option<Bound<'py, PyAny>>,
    pub require_table: Option<Bound<'py, PyAny>>,
    pub render_read_latest_sql: Option<Bound<'py, PyAny>>,
    pub node_names: Option<Bound<'py, PyAny>>,
    pub filtered_node_types: Option<Bound<'py, PyAny>>,
    pub connection: Option<Bound<'py, PyAny>>,
    pub execute: Option<Bound<'py, PyAny>>,
}
