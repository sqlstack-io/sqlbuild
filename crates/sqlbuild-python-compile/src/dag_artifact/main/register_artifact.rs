//! Register the artifact functions and classes.

use crate::dag_artifact::main::build_dag_json::build_dag_json;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the artifact functions and classes.
pub fn register_artifact(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [build_dag_json]);
    Ok(())
}
