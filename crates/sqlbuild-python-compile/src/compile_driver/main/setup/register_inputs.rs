//! Register the inputs functions and classes.

use crate::compile_driver::_helpers::setup::inputs::build_compile_inputs;
use crate::compile_driver::_helpers::setup::project::build_compiled_project_keywords_entry;
use crate::compile_driver::_helpers::setup::project::build_project_graph_keywords;
use crate::compile_driver::main::setup::build_python_relation_targets::build_python_relation_targets_entry;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the inputs functions and classes.
pub fn register_inputs(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(build_compiled_project_keywords_entry, module)?,
            wrap_pyfunction!(build_project_graph_keywords, module)?,
            wrap_pyfunction!(build_python_relation_targets_entry, module)?,
            wrap_pyfunction!(build_compile_inputs, module)?,
        ],
    )?;
    Ok(())
}
