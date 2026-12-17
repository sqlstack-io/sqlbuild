//! Register the native `sqb diff` functions.

use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;

use crate::bindings::_helpers::diff_report::command::execute_prepared_query_diff;
use crate::bindings::_helpers::diff_report::command::run_diff_command;
use crate::bindings::_helpers::diff_report::output::render_diff_output;
use crate::bindings::_helpers::diff_report::tolerances;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(render_diff_output, module)?,
            wrap_pyfunction!(run_diff_command, module)?,
            wrap_pyfunction!(execute_prepared_query_diff, module)?,
        ],
    )?;
    tolerances::register(module)
}
