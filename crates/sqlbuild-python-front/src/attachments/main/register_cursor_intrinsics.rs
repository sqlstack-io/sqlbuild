//! Register the cursor intrinsics functions and classes.

use crate::attachments::_helpers::cursor_intrinsics::cursor_intrinsics_analysis_sql;
use crate::attachments::_helpers::cursor_intrinsics::validated_model_cursor_intrinsics;
use crate::attachments::main::resolve_cursor_intrinsics::resolve_cursor_intrinsics;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the cursor intrinsics functions and classes.
pub fn register_cursor_intrinsics(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(validated_model_cursor_intrinsics, module)?,
            wrap_pyfunction!(cursor_intrinsics_analysis_sql, module)?,
            wrap_pyfunction!(resolve_cursor_intrinsics, module)?,
        ],
    )?;
    Ok(())
}
