//! Register the reference markers functions and classes.

use crate::attachments::_helpers::cursor_intrinsics::replace_cursor_markers;
use crate::attachments::main::assert_no_unresolved_sql_markers::assert_no_unresolved_sql_markers;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the reference markers functions and classes.
pub fn register_reference_markers(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [assert_no_unresolved_sql_markers, replace_cursor_markers]
    );
    Ok(())
}
