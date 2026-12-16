//! The refusal of a cursor window the selected nodes cannot take.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use sqlbuild_host::entries::models::ExecutorHost;
use sqlbuild_python_base::native_host::main::host_entry::host_entry;
use sqlbuild_python_base::records::main::construct::exception_from::exception_from;
use sqlbuild_python_base::records::main::construct::new_error::new_error;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::ErrorId;

use crate::plan_output::_helpers::window_use::{python_window_use, window_use};
use crate::plan_output::constants::{LOAD_COMMAND, UNBOUNDED_LOAD_HELP, UNUSED_WINDOW_HELP};

/// Refuse a `request` whose cursor window would bound none of a loader's rows under `sqb load` (X000), or that the nodes its own selection chose do not take (P001, as a window that leaves nothing to build); a planned Python asset that runs on its target takes it.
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
        let class = host_entry(py, ExecutorHost::ExecutorInputError);
        return Err(exception_from(
            class,
            &message,
            (None, Some(UNBOUNDED_LOAD_HELP)),
        ));
    }
    if !used
        && !inherited
        && !native_field(&plan, "selected_keys")?.is_empty()?
        && !python_window_use(pipeline)?
    {
        let message: &str = "--start-cursor/--end-cursor set a cursor window, but no selected \
             node uses a cursor, so the window would be ignored";
        let help = (None, Some(UNUSED_WINDOW_HELP));
        return Err(new_error(py, ErrorId::CompileInput, message, help));
    }
    Ok(())
}
