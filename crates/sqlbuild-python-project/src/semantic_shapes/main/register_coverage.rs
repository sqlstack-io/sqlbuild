//! Register the coverage functions and classes.

use crate::semantic_shapes::_helpers::coverage::semantic_coverage;
use crate::semantic_shapes::_helpers::source_bindings::source_binding_diagnostics_keywords_entry;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the coverage functions and classes.
pub fn register_coverage(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [source_binding_diagnostics_keywords_entry, semantic_coverage]
    );
    Ok(())
}
