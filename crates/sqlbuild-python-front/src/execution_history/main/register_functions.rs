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
use sqlbuild_python_base::add_functions;

/// Register the functions functions and classes.
pub fn register_functions(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            canonical_event_id,
            canonical_event_content,
            project_execution_runs,
            validate_history_page_limit,
            append_and_project,
            validate_stored_history_event,
            validate_history_event_filter,
            validate_history_run_filter,
            validate_history_page
        ]
    );
    Ok(())
}
