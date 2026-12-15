//! `sqb load`'s refusal of a cursor window over a loader without a cursor column.

use std::collections::BTreeSet;

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_python_base::records::main::construct::new_error::new_error;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::ErrorId;

use crate::plan_output::_helpers::unbounded_loaders::unbounded_loaders;
use crate::plan_output::constants::{LOAD_COMMAND, UNBOUNDED_LOAD_HELP};

/// Refuse a `sqb load` `request` whose cursor window would bound none of a loader's rows.
pub fn refuse_unbounded_loads(
    request: &Bound<'_, PyAny>,
    pipeline: &Bound<'_, PyAny>,
) -> PyResult<()> {
    let loaders: BTreeSet<String> = unbounded_loaders(&native_field(pipeline, "plan_output")?)?;
    if native_field(request, "command_name")?.extract::<String>()? != LOAD_COMMAND
        || loaders.is_empty()
    {
        return Ok(());
    }
    let quoted: Vec<String> = loaders.iter().map(|name| format!("'{name}'")).collect();
    let message: String = format!(
        "--start-cursor/--end-cursor set a cursor window, but loader {} declares no \
         cursor_column, so the window would not apply to it",
        quoted.join(", ")
    );
    Err(new_error(
        request.py(),
        ErrorId::PlannerInput,
        &message,
        (None, Some(UNBOUNDED_LOAD_HELP)),
    ))
}
