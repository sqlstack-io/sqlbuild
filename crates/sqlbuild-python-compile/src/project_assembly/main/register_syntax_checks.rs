//! Register the syntax checks functions and classes.

use crate::project_assembly::_helpers::syntax_checks::standalone_pivot_models;
use crate::project_assembly::main::model_placeholders::model_placeholders;
use crate::project_assembly::main::model_syntax_checks::model_syntax_checks;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the syntax checks functions and classes.
pub fn register_syntax_checks(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            model_placeholders,
            model_syntax_checks,
            standalone_pivot_models
        ]
    );
    Ok(())
}
