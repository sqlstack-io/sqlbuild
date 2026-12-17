//! Future cursor safety evidence and exception boundary.

use crate::planner_resolution::_helpers::cursor::cursor_safety::horizon;
use crate::planner_resolution::_helpers::cursor::cursor_safety::replace;
use crate::planner_resolution::_helpers::cursor::cursor_safety::safety_duration;
use crate::planner_resolution::_helpers::cursor::cursor_safety::safety_error;
use crate::planner_resolution::_helpers::cursor::cursor_safety::timestamp_bound;
use crate::planner_resolution::_helpers::cursor::cursor_safety::utc_clock;
use pyo3::prelude::Bound;
use pyo3::prelude::PyAny;
use pyo3::prelude::PyAnyMethods;
use pyo3::prelude::PyResult;
use pyo3::prelude::Python;
use pyo3::types::{PyDict, PyTuple};
use pyo3::{IntoPyObject, pyfunction};
use sqlbuild_cursor::algebra::main::compare::compare;
use sqlbuild_cursor::algebra::main::next_boundary::next_boundary;
use sqlbuild_cursor::algebra::main::render::render;
use sqlbuild_cursor::algebra::models::{Grain, Scalar};
use sqlbuild_python_base::boundary::main::call_with::call_with;
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::records::main::construct::new_record_with::new_record_with;
use sqlbuild_python_base::records::main::construct::record_class::record_class;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::ErrorId;
use sqlbuild_python_base::records::types::RecordId;
use sqlbuild_python_front::cursor::models::CursorSession;
use std::cmp::Ordering;

#[pyfunction]
#[pyo3(signature = (**kwargs))]
pub(crate) fn resolve_future_cursor_safety<'py>(
    py: Python<'py>,
    kwargs: Option<Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let args = KeywordArguments::read(
        py,
        "resolve_future_cursor_safety",
        kwargs,
        (
            &[
                "bounds",
                "cursor_type",
                "cursor_grain",
                "config",
                "invocation_time",
                "has_complete_override",
            ],
            &["input_evidence"],
        ),
    )?;
    let bounds = args.value("bounds")?;
    let config = args.value("config")?;
    let clock = args.value("invocation_time")?;
    if config.is_none()
        || native_field(&config, "max_distance")?.is_none()
        || !args.value("cursor_type")?.eq("timestamp")?
        || clock.is_none()
        || args.flag("has_complete_override")?
    {
        return Ok(bounds);
    }
    let distance = native_field(&config, "max_distance")?;
    let duration = safety_duration(&distance, true)?;
    let start = native_field(&bounds, "start")?;
    let end = native_field(&bounds, "end")?;
    if !timestamp_bound(&start)? || !timestamp_bound(&end)? {
        return Ok(bounds);
    }
    let session = CursorSession::new(py)?;
    let cursor_grain = args.value("cursor_grain")?;
    let allowed_start = horizon(&session, &end, (&clock, &cursor_grain), &duration)?;
    let grain = if cursor_grain.is_truthy()? {
        session.grain(&cursor_grain)?.unwrap_or(Grain::Second)
    } else {
        Grain::Second
    };
    let allowed_end = session.checked(next_boundary(&allowed_start, Some(grain)))?;
    let typed_start = session.scalar(&start)?;
    let typed_end = session.scalar(&end)?;
    let future_start =
        session.checked(compare(&typed_start, &allowed_start, &session))? == Ordering::Greater;
    let future_end =
        session.checked(compare(&typed_end, &allowed_end, &session))? == Ordering::Greater;
    if !future_start && !future_end {
        return Ok(bounds);
    }
    let evidence = args.value("input_evidence")?;
    let evidence = if evidence.is_none() {
        PyTuple::empty(py).into_any()
    } else {
        evidence
    };
    let mut determining: Option<(Bound<'py, PyAny>, Scalar)> = None;
    for item in evidence.try_iter()? {
        let item = item?;
        let maximum = session.scalar(&native_field(&item, "maximum")?)?;
        let smaller = if let Some((_, previous)) = &determining {
            session.checked(compare(&maximum, previous, &session))? == Ordering::Less
        } else {
            true
        };
        if smaller {
            determining = Some((item, maximum));
        }
    }
    if native_field(&config, "action")?.eq("error")? {
        return Err(safety_error(
            py,
            ErrorId::FutureCursorSafety,
            &format!(
                "future cursor safety limit exceeded: effective bounds ['{}', '{}') exceed maximum allowed bounds ['{}', '{}') (cursors.future.max_distance={})",
                session.checked(render(&typed_start, &session))?,
                session.checked(render(&typed_end, &session))?,
                session.checked(render(&allowed_start, &session))?,
                session.checked(render(&allowed_end, &session))?,
                distance.str()?
            ),
        ));
    }
    // Within `warn_after` of the invocation, the cap still applies but is reported as a note.
    let warn_after = native_field(&config, "warn_after")?;
    let warns = if warn_after.is_none() {
        true
    } else {
        let warn_start = horizon(
            &session,
            &end,
            (&clock, &cursor_grain),
            &safety_duration(&warn_after, true)?,
        )?;
        let warn_end = session.checked(next_boundary(&warn_start, Some(grain)))?;
        session.checked(compare(&typed_start, &warn_start, &session))? == Ordering::Greater
            || session.checked(compare(&typed_end, &warn_end, &session))? == Ordering::Greater
    };
    let applied_end = if future_end {
        session.python_scalar(&allowed_end)?
    } else {
        end.clone()
    };
    let determining_field = |field: &str| -> PyResult<Bound<'py, PyAny>> {
        if let Some((item, _)) = &determining {
            native_field(item, field)
        } else {
            Ok(py.None().into_bound(py))
        }
    };
    let safety = new_record_with(
        py,
        RecordId::FutureCursorSafetyEvidence,
        &[
            ("action", native_field(&config, "action")?),
            ("max_distance", distance),
            (
                "invocation_time",
                call_with(
                    &record_class(py, RecordId::TimestampValue)?,
                    &[("value", utc_clock(&clock)?)],
                )?,
            ),
            ("discovered_start", start.clone()),
            ("discovered_end", end),
            ("applied_start", start),
            ("applied_end", applied_end.clone()),
            (
                "maximum_allowed_start",
                session.python_scalar(&allowed_start)?,
            ),
            ("maximum_allowed_end", session.python_scalar(&allowed_end)?),
            (
                "future_start_detected",
                future_start.into_pyobject(py)?.to_owned().into_any(),
            ),
            (
                "future_end_detected",
                future_end.into_pyobject(py)?.to_owned().into_any(),
            ),
            ("determining_relation", determining_field("relation")?),
            (
                "determining_cursor_column",
                determining_field("cursor_column")?,
            ),
            ("inputs", evidence),
            ("warn_after", warn_after),
            ("warns", warns.into_pyobject(py)?.to_owned().into_any()),
        ],
    )?;
    replace(&bounds, &[("end", applied_end), ("future_safety", safety)])
}
