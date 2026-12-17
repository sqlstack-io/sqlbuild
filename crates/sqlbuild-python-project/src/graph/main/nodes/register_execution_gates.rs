//! Register the execution gates functions and classes.

use crate::graph::main::nodes::model_python_hook_names::model_python_hook_names;
use crate::graph::main::nodes::sql_ref_key::sql_ref_key;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the execution gates functions and classes.
pub fn register_execution_gates(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [model_python_hook_names, sql_ref_key]);
    Ok(())
}
