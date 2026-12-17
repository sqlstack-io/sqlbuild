//! Register the display functions and classes.

use crate::plan_output::_helpers::display::format_waiting_on_empty_inputs;
use crate::plan_output::_helpers::plan_json::format_plan_json_keywords_entry;
use crate::plan_output::_helpers::plan_text::format_plan_entry_entry;
use crate::plan_output::main::aligned_timestamp_bounds::aligned_timestamp_bounds;
use crate::plan_output::main::cursor_bound_display::cursor_bound_display;
use crate::plan_output::main::inclusive_cursor_end::inclusive_cursor_end;
use crate::plan_output::main::resolve_effective_microbatch_batch_size::resolve_effective_microbatch_batch_size;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the display functions and classes.
pub fn register_display(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            format_plan_entry_entry,
            format_plan_json_keywords_entry,
            inclusive_cursor_end,
            cursor_bound_display,
            format_waiting_on_empty_inputs,
            resolve_effective_microbatch_batch_size,
            aligned_timestamp_bounds
        ]
    );
    Ok(())
}
