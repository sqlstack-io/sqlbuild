//! Register the functions functions and classes.

use crate::execution_history::_helpers::functions::append_and_project;
use crate::execution_history::_helpers::functions::canonical_event_content;
use crate::execution_history::_helpers::functions::canonical_event_id;
use crate::execution_history::_helpers::functions::project_execution_runs;
use crate::execution_history::_helpers::functions::validate_history_event_filter;
use crate::execution_history::_helpers::functions::validate_history_page;
use crate::execution_history::_helpers::functions::validate_history_page_limit;
use crate::execution_history::_helpers::functions::validate_history_run_filter;
use crate::execution_history::_helpers::functions::validate_stored_history_event;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the functions functions and classes.
pub fn register_functions(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(canonical_event_id, module)?,
            wrap_pyfunction!(canonical_event_content, module)?,
            wrap_pyfunction!(project_execution_runs, module)?,
            wrap_pyfunction!(validate_history_page_limit, module)?,
            wrap_pyfunction!(append_and_project, module)?,
            wrap_pyfunction!(validate_stored_history_event, module)?,
            wrap_pyfunction!(validate_history_event_filter, module)?,
            wrap_pyfunction!(validate_history_run_filter, module)?,
            wrap_pyfunction!(validate_history_page, module)?,
        ],
    )?;
    Ok(())
}
