//! The future-end and automatic-start policies effective for one model.

use crate::planner_entries::models::ModelPlanContext;
use crate::planner_phases::main::inputs::class_field::class_field;
use crate::planner_resolution::_helpers::cursor::cursor_policies::{
    future_cursor_config, refuse_short_warn_after, start_cursor_config,
};
use crate::planner_resolution::main::cursor::config_str::config_str;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};

/// The future-end and automatic-start policies effective for one model; a cursor model's `warn_after` shorter than its cap is refused.
pub fn cursor_safety_configs<'py>(
    model: &Bound<'py, PyAny>,
    context: &Bound<'py, PyAny>,
) -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyAny>)> {
    let future = future_cursor_config(
        model,
        &class_field(context, |c: &ModelPlanContext| &c.future_cursor_config)?,
    )?;
    let start = start_cursor_config(
        model,
        &class_field(context, |c: &ModelPlanContext| &c.start_cursor_config)?,
    )?;
    if !config_str(model, "cursor")?.is_none() {
        refuse_short_warn_after(&future, &start)?;
    }
    Ok((future, start))
}
