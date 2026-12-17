//! Register the latest rows functions and classes.

use crate::fingerprints::_helpers::storage_io::build_create_table_sql;
use crate::fingerprints::_helpers::storage_io::build_read_latest_sql;
use crate::fingerprints::_helpers::storage_io::read_latest_fingerprints_keywords_entry;
use crate::fingerprints::_helpers::storage_io::write_fingerprint;
use crate::fingerprints::_helpers::storage_io::write_fingerprints;
use crate::fingerprints::main::select_latest_fingerprints::select_latest_fingerprints;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the latest rows functions and classes.
pub fn register_latest_rows(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(build_create_table_sql, module)?,
            wrap_pyfunction!(build_read_latest_sql, module)?,
            wrap_pyfunction!(read_latest_fingerprints_keywords_entry, module)?,
            wrap_pyfunction!(write_fingerprint, module)?,
            wrap_pyfunction!(write_fingerprints, module)?,
            wrap_pyfunction!(select_latest_fingerprints, module)?,
        ],
    )?;
    Ok(())
}
