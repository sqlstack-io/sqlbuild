//! Register the cursor intrinsics functions and classes.

use crate::attachments::_helpers::cursor_intrinsics::cursor_intrinsics_analysis_sql;
use crate::attachments::_helpers::cursor_intrinsics::validated_model_cursor_intrinsics;
use crate::attachments::main::resolve_cursor_intrinsics::resolve_cursor_intrinsics;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the cursor intrinsics functions and classes.
pub fn register_cursor_intrinsics(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            validated_model_cursor_intrinsics,
            cursor_intrinsics_analysis_sql,
            resolve_cursor_intrinsics
        ]
    );
    Ok(())
}
