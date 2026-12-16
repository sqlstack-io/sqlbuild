//! The refusal of a cursor window the selected nodes cannot take.

use pyo3::PyErr;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::{PyDict, PyDictMethods};
use sqlbuild_host::entries::models::ExecutorHost;
use sqlbuild_python_base::native_host::main::host_entry::host_entry;
use sqlbuild_python_base::records::main::construct::new_error::new_error;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::ErrorId;

use crate::plan_output::_helpers::window_use::window_use;
use crate::plan_output::constants::{LOAD_COMMAND, UNBOUNDED_LOAD_HELP, UNUSED_WINDOW_HELP};

/// Refuse a `request` whose cursor window would bound none of a loader's rows under `sqb load` (X000), or that the nodes its own selection chose do not take (P001, as a window that leaves nothing to build).
pub fn refuse_unusable_windows(
    request: &Bound<'_, PyAny>,
    pipeline: &Bound<'_, PyAny>,
    inherited: bool,
) -> PyResult<()> {
    let py: Python<'_> = request.py();
    let plan: Bound<'_, PyAny> = native_field(pipeline, "plan_output")?;
    let Some((loaders, used)) = window_use(&plan)? else {
        return Ok(());
    };
    if native_field(request, "command_name")?.extract::<String>()? == LOAD_COMMAND
        && !loaders.is_empty()
    {
        let quoted: Vec<String> = loaders.iter().map(|name| format!("'{name}'")).collect();
        let message: String = format!(
            "--start-cursor/--end-cursor set a cursor window, but loader {} declares no \
             cursor_column, so the window would not apply to it",
            quoted.join(", ")
        );
        return Err(executor_input_error(py, &message, UNBOUNDED_LOAD_HELP));
    }
    if !used && !inherited && !native_field(&plan, "selected_keys")?.is_empty()? {
        let message: &str = "--start-cursor/--end-cursor set a cursor window, but no selected \
             node uses a cursor, so the window would be ignored";
        let help = (None, Some(UNUSED_WINDOW_HELP));
        return Err(new_error(py, ErrorId::CompileInput, message, help));
    }
    Ok(())
}

/// `ExecutorInputError(message, help=help)`, the error and code `sqb load` refuses its inputs with.
fn executor_input_error(py: Python<'_>, message: &str, help: &str) -> PyErr {
    host_entry(py, ExecutorHost::ExecutorInputError)
        .and_then(|class| {
            let keywords: Bound<'_, PyDict> = PyDict::new(py);
            keywords.set_item("help", help)?;
            class.call((message,), Some(&keywords))
        })
        .map_or_else(|error| error, PyErr::from_value)
}
