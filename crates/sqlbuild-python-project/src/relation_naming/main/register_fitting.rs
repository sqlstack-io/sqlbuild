//! Register the fitting functions and classes.

use crate::relation_naming::_helpers::fitting::fit_artifact_logical_name;
use crate::relation_naming::_helpers::fitting::fit_auxiliary_relation_name;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the fitting functions and classes.
pub fn register_fitting(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [fit_artifact_logical_name, fit_auxiliary_relation_name]
    );
    Ok(())
}
