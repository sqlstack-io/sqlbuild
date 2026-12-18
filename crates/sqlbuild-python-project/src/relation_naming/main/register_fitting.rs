//! Register the fitting functions and classes.

use crate::relation_naming::_helpers::fitting::fit_artifact_logical_name;
use crate::relation_naming::_helpers::fitting::fit_auxiliary_relation_name;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the fitting functions and classes.
pub fn register_fitting(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(fit_artifact_logical_name, module)?,
            wrap_pyfunction!(fit_auxiliary_relation_name, module)?,
        ],
    )?;
    Ok(())
}
