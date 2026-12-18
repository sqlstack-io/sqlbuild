//! Register the display plan functions and classes.

use crate::planner_entries::main::plans::build_display_only_sqlbuild_plan::build_display_only_sqlbuild_plan;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the display plan functions and classes.
pub fn register_display_plan(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [wrap_pyfunction!(build_display_only_sqlbuild_plan, module)?],
    )?;
    Ok(())
}
