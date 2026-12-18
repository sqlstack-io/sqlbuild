//! Register the selection functions and classes.

use crate::dag_artifact::_helpers::selection::load_sqlbuild_dag;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the selection functions and classes.
pub fn register_selection(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(module, [wrap_pyfunction!(load_sqlbuild_dag, module)?])?;
    Ok(())
}
