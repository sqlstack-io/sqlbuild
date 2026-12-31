//! Register the queries functions and classes, and the shared parse call depth.

use crate::analysis::_helpers::queries::{
    anchor_file_paths, query_fingerprint, reserves_relation_name,
};
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_analysis::parse_guard::constants::MAX_FUNCTION_CALL_DEPTH;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;
use sqlbuild_python_project::analysis::main::register_binding_catalog::register_binding_catalog;
use sqlbuild_python_project::references::main::register_explicit_references::register_explicit_references;

/// Register the queries functions and classes.
pub fn register_queries(module: &Bound<'_, PyModule>) -> PyResult<()> {
    register_binding_catalog(module)?;
    crate::analysis::_helpers::required_columns::register(module)?;
    register_explicit_references(module)?;
    crate::analysis::_helpers::binding_locations::register(module)?;
    add_functions(
        module,
        [
            wrap_pyfunction!(query_fingerprint, module)?,
            wrap_pyfunction!(reserves_relation_name, module)?,
            wrap_pyfunction!(anchor_file_paths, module)?,
        ],
    )?;
    module.add("MAX_FUNCTION_CALL_DEPTH", MAX_FUNCTION_CALL_DEPTH)?;
    Ok(())
}
