//! Register the python lifecycle functions and classes.

use crate::graph::main::python_nodes::build_python_sql_run_lifecycle::build_python_sql_run_lifecycle;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the python lifecycle functions and classes.
pub fn register_python_lifecycle(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [build_python_sql_run_lifecycle]);
    Ok(())
}
