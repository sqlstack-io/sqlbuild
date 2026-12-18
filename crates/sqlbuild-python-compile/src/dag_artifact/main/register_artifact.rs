//! Register the artifact functions and classes.

use crate::dag_artifact::main::build_dag_json::build_dag_json;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the artifact functions and classes.
pub fn register_artifact(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(module, [wrap_pyfunction!(build_dag_json, module)?])?;
    Ok(())
}
