//! Register the native `sqb diff` functions.

use pyo3::prelude::{Bound, PyModule, PyResult};

use crate::bindings::_helpers::diff_report::command::execute_prepared_query_diff;
use crate::bindings::_helpers::diff_report::command::run_diff_command;
use crate::bindings::_helpers::diff_report::output::render_diff_output;
use crate::bindings::_helpers::diff_report::tolerances;
use sqlbuild_python_base::add_functions;

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            render_diff_output,
            run_diff_command,
            execute_prepared_query_diff
        ]
    );
    tolerances::register(module)
}
