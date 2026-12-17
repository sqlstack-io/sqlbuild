//! Register the coverage functions and classes.

use crate::semantic_shapes::_helpers::coverage::semantic_coverage;
use crate::semantic_shapes::_helpers::source_bindings::source_binding_diagnostics_keywords_entry;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the coverage functions and classes.
pub fn register_coverage(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(source_binding_diagnostics_keywords_entry, module)?,
            wrap_pyfunction!(semantic_coverage, module)?,
        ],
    )?;
    Ok(())
}
