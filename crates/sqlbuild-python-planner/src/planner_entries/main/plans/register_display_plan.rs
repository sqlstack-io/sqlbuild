//! Register the display plan functions and classes.

use crate::planner_entries::main::plans::build_display_only_sqlbuild_plan::build_display_only_sqlbuild_plan;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the display plan functions and classes.
pub fn register_display_plan(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [build_display_only_sqlbuild_plan]);
    Ok(())
}
