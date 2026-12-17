//! Register the nullability functions and classes.

use crate::type_system::_helpers::nullability::infer_conditional_result_nullability;
use crate::type_system::_helpers::nullability::infer_first_arg_nullability;
use crate::type_system::_helpers::nullability::infer_safe_cast_nullability;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the nullability functions and classes.
pub fn register_nullability(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(infer_first_arg_nullability, module)?,
            wrap_pyfunction!(infer_conditional_result_nullability, module)?,
            wrap_pyfunction!(infer_safe_cast_nullability, module)?,
        ],
    )?;
    Ok(())
}
