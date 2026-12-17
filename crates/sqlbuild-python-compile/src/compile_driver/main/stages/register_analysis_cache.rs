//! Register the analysis cache functions and classes.

use crate::compile_driver::_helpers::stages::analysis_cache::build_analysis_cache_context;
use crate::compile_driver::_helpers::stages::assembly::assemble_project_keywords_entry;
use crate::compile_driver::main::stages::build_deferred_locations::build_deferred_locations_entry;
use crate::compile_driver::main::stages::gather_deferred_relations::gather_deferred_relations_entry;
use crate::compile_driver::main::stages::register_discovery::discover_project_inputs_keywords_entry;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the analysis cache functions and classes.
pub fn register_analysis_cache(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(assemble_project_keywords_entry, module)?,
            wrap_pyfunction!(build_deferred_locations_entry, module)?,
            wrap_pyfunction!(discover_project_inputs_keywords_entry, module)?,
            wrap_pyfunction!(gather_deferred_relations_entry, module)?,
            wrap_pyfunction!(build_analysis_cache_context, module)?,
        ],
    )?;
    Ok(())
}
