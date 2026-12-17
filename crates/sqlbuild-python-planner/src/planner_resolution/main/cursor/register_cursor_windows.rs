//! Register the cursor windows functions and classes.

use crate::planner_resolution::_helpers::cursor::cursor_windows::cursor_window_override_flags;
use crate::planner_resolution::_helpers::cursor::cursor_windows::decide_empty_cursor_inputs;
use crate::planner_resolution::_helpers::cursor::cursor_windows::empty_cursor_window;
use crate::planner_resolution::_helpers::cursor::cursor_windows::empty_input_rebuild_refusal;
use crate::planner_resolution::_helpers::cursor::cursor_windows::normalize_cursor_snapshot_grain;
use crate::planner_resolution::main::cursor::resolve_effective_timestamp_grain::resolve_effective_timestamp_grain;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the cursor windows functions and classes.
pub fn register_cursor_windows(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            decide_empty_cursor_inputs,
            empty_cursor_window,
            cursor_window_override_flags,
            empty_input_rebuild_refusal,
            resolve_effective_timestamp_grain,
            normalize_cursor_snapshot_grain
        ]
    );
    Ok(())
}
