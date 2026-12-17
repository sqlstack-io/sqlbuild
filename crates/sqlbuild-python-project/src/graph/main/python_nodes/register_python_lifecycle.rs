//! Register the python lifecycle functions and classes.

use crate::graph::main::python_nodes::build_python_sql_run_lifecycle::build_python_sql_run_lifecycle;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the python lifecycle functions and classes.
pub fn register_python_lifecycle(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [wrap_pyfunction!(build_python_sql_run_lifecycle, module)?],
    )?;
    Ok(())
}
