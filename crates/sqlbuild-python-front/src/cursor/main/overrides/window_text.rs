//! How a plan names the cursor window a sink covers.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_python_base::records::main::fields::field::field as native_field;

use crate::cursor::main::scalars::render_value::render_value;

/// `overrides` (a typed `CursorOverrides`, or `None`) as `window from <start> through <end>`, naming only the bounds it sets, its end included as the flag gives it; `None` without a window.
pub fn window_text(overrides: &Bound<'_, PyAny>) -> PyResult<Option<String>> {
    if overrides.is_none() {
        return Ok(None);
    }
    let bound = |names: [&str; 3]| -> PyResult<Option<String>> {
        for name in names {
            let value: Bound<'_, PyAny> = native_field(overrides, name)?;
            if !value.is_none() {
                return Ok(Some(
                    match value.is_instance_of::<pyo3::types::PyString>() {
                        true => value.extract()?,
                        false => render_value(&value)?,
                    },
                ));
            }
        }
        Ok(None)
    };
    let start: Option<String> = bound(["start_ts", "start_int", "start"])?;
    let end: Option<String> = bound(["end_ts", "end_int", "end"])?;
    Ok(match (start, end) {
        (Some(start), Some(end)) => Some(format!("window from {start} through {end}")),
        (Some(start), None) => Some(format!("window from {start}")),
        (None, Some(end)) => Some(format!("window through {end}")),
        (None, None) => None,
    })
}
