//! Register the latest rows functions and classes.

use crate::fingerprints::_helpers::storage_io::build_create_table_sql;
use crate::fingerprints::_helpers::storage_io::build_read_latest_sql;
use crate::fingerprints::_helpers::storage_io::read_latest_fingerprints_keywords_entry;
use crate::fingerprints::_helpers::storage_io::write_fingerprint;
use crate::fingerprints::_helpers::storage_io::write_fingerprints;
use crate::fingerprints::main::select_latest_fingerprints::select_latest_fingerprints;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the latest rows functions and classes.
pub fn register_latest_rows(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            build_create_table_sql,
            build_read_latest_sql,
            read_latest_fingerprints_keywords_entry,
            write_fingerprint,
            write_fingerprints,
            select_latest_fingerprints
        ]
    );
    Ok(())
}
