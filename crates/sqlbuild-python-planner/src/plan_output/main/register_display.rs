//! Register the display functions and classes.

use crate::plan_output::_helpers::display::format_waiting_on_empty_inputs;
use crate::plan_output::_helpers::plan_json::format_plan_json_keywords_entry;
use crate::plan_output::_helpers::plan_text::format_plan_entry_entry;
use crate::plan_output::main::aligned_timestamp_bounds::aligned_timestamp_bounds;
use crate::plan_output::main::cursor_bound_display::cursor_bound_display;
use crate::plan_output::main::inclusive_cursor_end::inclusive_cursor_end;
use crate::plan_output::main::resolve_effective_microbatch_batch_size::resolve_effective_microbatch_batch_size;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the display functions and classes.
pub fn register_display(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(format_plan_entry_entry, module)?,
            wrap_pyfunction!(format_plan_json_keywords_entry, module)?,
            wrap_pyfunction!(inclusive_cursor_end, module)?,
            wrap_pyfunction!(cursor_bound_display, module)?,
            wrap_pyfunction!(format_waiting_on_empty_inputs, module)?,
            wrap_pyfunction!(resolve_effective_microbatch_batch_size, module)?,
            wrap_pyfunction!(aligned_timestamp_bounds, module)?,
        ],
    )?;
    Ok(())
}
