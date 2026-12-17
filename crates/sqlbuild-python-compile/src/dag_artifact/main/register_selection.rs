//! Register the selection functions and classes.

use crate::dag_artifact::_helpers::selection::load_sqlbuild_dag;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the selection functions and classes.
pub fn register_selection(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [load_sqlbuild_dag]);
    Ok(())
}
