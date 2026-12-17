//! Register the sources functions and classes.

use crate::planner_resolution::_helpers::references::sources::render_source_read_relation;
use crate::planner_resolution::_helpers::references::sources::resolve_source_references;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the sources functions and classes.
pub fn register_sources(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(resolve_source_references, module)?,
            wrap_pyfunction!(render_source_read_relation, module)?,
        ],
    )?;
    Ok(())
}
