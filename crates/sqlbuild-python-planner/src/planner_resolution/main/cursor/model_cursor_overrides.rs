//! Resolve typed cursor overrides to generic start/end for one model.

use crate::planner_resolution::_helpers::cursor::cursor_ranges::compile_input_error;
use crate::planner_resolution::_helpers::cursor::cursor_ranges::config_bound;
use crate::planner_resolution::_helpers::cursor::cursor_ranges::order;
use crate::planner_resolution::_helpers::cursor::cursor_ranges::order_end;
use crate::planner_resolution::_helpers::cursor::cursor_ranges::token;
use crate::planner_resolution::main::cursor::config_str::config_str;
use crate::planner_resolution::models::WindowFit;
use crate::planner_resolution::types::{CursorBounds, FallbackBounds};
use dagnet_cursor::planner::models::CursorOverrides;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::types::PyString;
use sqlbuild_python_front::cursor::models::CursorSession;
use sqlbuild_python_project::compiled_views::main::compiled_models::name_object::name_object;
use std::cmp::Ordering;

/// Resolve typed cursor overrides to generic start/end for one model, fitted to its `cursor_start` floor: a window that starts before the floor starts at it, and one that ends at or before it builds nothing.
pub fn model_cursor_overrides<'py>(
    model: &Bound<'py, PyAny>,
    cursor_overrides: &CursorOverrides<Bound<'py, PyAny>>,
    fallback: FallbackBounds<'_, 'py>,
) -> PyResult<(CursorBounds<'py>, WindowFit)> {
    let py = model.py();
    let cursor_type = config_str(model, "cursor_type")?;
    let (start, end) = cursor_overrides.resolve(
        cursor_type.extract::<Option<String>>()?.as_deref(),
        fallback,
    );
    let render = |value: &Bound<'py, PyAny>| {
        if value.is_none() || value.is_instance_of::<PyString>() {
            Ok(value.clone())
        } else {
            token(py, value)
        }
    };
    let mut resolved_start = render(start)?;
    let resolved_end = render(end)?;
    let session = CursorSession::new(py)?;
    let name = name_object(model)?.str()?;
    let cursor_start = config_bound(model, "cursor_start")?;
    let cursor_end = config_bound(model, "cursor_end")?;
    let mut fit = WindowFit::Inside;
    if !cursor_start.is_none() {
        let floor = cursor_start.clone();
        if !resolved_end.is_none()
            && order_end(&session, (&resolved_end, &floor), &cursor_type)? != Ordering::Greater
        {
            let shown = |value: &Bound<'py, PyAny>| -> PyResult<String> {
                Ok(if value.is_none() {
                    "the start".to_owned()
                } else {
                    value.str()?.to_string()
                })
            };
            fit = WindowFit::BeforeFloor {
                floor: floor.str()?.to_string(),
                window: format!("{} to {}", shown(&resolved_start)?, shown(&resolved_end)?),
            };
        } else if !resolved_start.is_none()
            && order(&session, (&resolved_start, &floor), &cursor_type)? == Ordering::Less
        {
            fit = WindowFit::Clamped {
                requested: resolved_start.str()?.to_string(),
                floor: floor.str()?.to_string(),
            };
            resolved_start = floor;
        }
    }
    if !cursor_end.is_none() {
        let beyond = [
            (
                &resolved_start,
                "start",
                "at or beyond",
                !resolved_start.is_none()
                    && order(&session, (&resolved_start, &cursor_end), &cursor_type)?
                        != Ordering::Less,
            ),
            (
                &resolved_end,
                "end",
                "beyond",
                !resolved_end.is_none()
                    && order_end(&session, (&resolved_end, &cursor_end), &cursor_type)?
                        == Ordering::Greater,
            ),
        ];
        for (value, label, reach, past_end) in beyond {
            if past_end {
                return Err(compile_input_error(
                    py,
                    format!(
                        "model '{name}': explicit {label} {} is {reach} exclusive cursor_end {}",
                        value.str()?,
                        cursor_end.str()?
                    ),
                ));
            }
        }
    }
    Ok(((resolved_start, resolved_end), fit))
}
