//! Register the sql references functions and classes.

use crate::sqltext::_helpers::sql_references::SqlReferenceScanner;
use crate::sqltext::_helpers::sql_references::scan_sql_reference_calls;
use crate::sqltext::main::extract_references::extract_references;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the sql references functions and classes.
pub fn register_sql_references(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<SqlReferenceScanner>()?;
    add_functions!(module, [scan_sql_reference_calls, extract_references]);
    Ok(())
}
