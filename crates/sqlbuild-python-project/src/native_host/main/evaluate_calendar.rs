//! Renew only the published calendar in the location's isolated interpreter.

use crate::native_host::_helpers::orchestration_triggers::{
    calendar_session, calendar_sources, calendar_times,
};
use crate::project_snapshot::main::python_declarations::python_declarations;
use dagnet_control::scheduler::models::Schedule;
use dagnet_server::calendars::models::{CalendarAnswer, CalendarRequest};
use pyo3::{IntoPyObject, PyResult, Python};
use sqlbuild_python_base::boundary::main::within::within;
use sqlbuild_python_base::orchestration_reads::main::{
    environment_hash::environment_hash, imported_declarations::imported_declarations,
};
use sqlbuild_python_front::discovery::main::sources::orchestration_declarations::orchestration_declarations;
use std::path::Path;

/// Callback failures never send provider exceptions or secrets to the server.
pub fn evaluate_calendar(
    py: Python<'_>,
    project_dir: &Path,
    version: &str,
    request: &CalendarRequest,
) -> PyResult<CalendarAnswer> {
    let Ok((name, timezone, sources)) =
        serde_json::from_str::<(String, String, String)>(&request.callback)
    else {
        return Ok(CalendarAnswer::Unsupported);
    };
    if py.detach(|| calendar_sources(project_dir))? != sources
        || environment_hash(py, project_dir, version)? != request.environment_hash
    {
        return Ok(CalendarAnswer::SourceUnavailable);
    }
    let inventory = orchestration_declarations(project_dir.into_pyobject(py)?.as_any())?;
    let declarations =
        imported_declarations(py, python_declarations(py, project_dir, &inventory)?)?;
    let Some(calendar) = declarations.calendars.get(&name) else {
        return Ok(CalendarAnswer::SourceUnavailable);
    };
    let (session, providers) = calendar_session(py, project_dir)?;
    let (schedule, evaluated_through, _) = within(&session, |_| {
        calendar_times(
            (calendar, &timezone),
            &session,
            &providers,
            (request.start, Some(request.end)),
        )
    })?;
    let Schedule::Calendar { times, refresh_at } = schedule else {
        return Ok(CalendarAnswer::Unsupported);
    };
    if py.detach(|| calendar_sources(project_dir))? != sources {
        return Ok(CalendarAnswer::SourceUnavailable);
    }
    Ok(CalendarAnswer::Completed {
        times: times.into_iter().collect(),
        evaluated_through,
        refresh_at,
    })
}
