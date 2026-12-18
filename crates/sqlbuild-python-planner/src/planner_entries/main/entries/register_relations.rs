//! Register the relations functions and classes.

use crate::planner_entries::_helpers::entries::relations::build_planner_relations_context;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the relations functions and classes.
pub fn register_relations(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [wrap_pyfunction!(build_planner_relations_context, module)?],
    )?;
    Ok(())
}
