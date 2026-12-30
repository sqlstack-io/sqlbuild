//! Each calendar request's trigger, with each (calendar, timezone) pair evaluated once.

use crate::native_host::_helpers::orchestration_triggers::calendar_session;
use crate::native_host::_helpers::orchestration_triggers::calendar_times;
use crate::native_host::models::CalendarRequest;
use chrono::{DateTime, Timelike, Utc};
use dagnet_control::scheduler::models::Schedule;
use dagnet_server::calendars::models::CalendarRenewal;
use dagnet_server::declarations::models::TriggerDefinition;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::{Bound, PyAny, PyResult, Python};
use sqlbuild_orchestration::declarations::models::Definitions;
use sqlbuild_python_base::boundary::main::within::within;
use sqlbuild_python_base::orchestration_reads::main::orchestration_code_hash::orchestration_code_hash;
use std::collections::BTreeMap;
use std::path::Path;

/// Each calendar request's trigger, with each (calendar, timezone) pair evaluated once.
pub fn compile_calendars(
    py: Python<'_>,
    project_dir: &Path,
    (calendars, requests): (&BTreeMap<String, Bound<'_, PyAny>>, Vec<CalendarRequest>),
    mut definitions: Definitions,
) -> PyResult<Definitions> {
    if requests.is_empty() {
        return Ok(definitions);
    }
    let (session, by_name) = calendar_session(py, project_dir)?;
    let sources = py.detach(|| orchestration_code_hash(project_dir))?;
    let now = Utc::now();
    let start = now
        .with_nanosecond(now.timestamp_subsec_micros() * 1_000)
        .ok_or_else(|| PyValueError::new_err("calendar clock is out of range"))?;
    within(&session, |_| {
        let mut evaluated: BTreeMap<_, PyResult<(Schedule, DateTime<Utc>, u32)>> = BTreeMap::new();
        for request in requests {
            let key = (request.calendar.clone(), request.timezone.clone());
            let (schedule, evaluated_through, horizon_seconds) = evaluated
                .entry(key)
                .or_insert_with(|| {
                    let calendar = calendars.get(&request.calendar).ok_or_else(|| {
                        PyValueError::new_err(format!(
                            "calendar '{}' is not declared by a calendar module",
                            request.calendar
                        ))
                    })?;
                    calendar_times(
                        (calendar, &request.timezone),
                        &session,
                        &by_name,
                        (start, None),
                    )
                    .map_err(|error| {
                        PyValueError::new_err(format!("calendar '{}': {error}", request.calendar))
                    })
                })
                .as_ref()
                .map_err(|e| e.clone_ref(py))?
                .clone();
            definitions.calendar_renewals.insert(
                request.trigger.job_key.clone(),
                CalendarRenewal {
                    callback: serde_json::json!([request.calendar, request.timezone, sources])
                        .to_string(),
                    evaluated_through,
                    horizon_seconds,
                },
            );
            let mut trigger = TriggerDefinition {
                schedule,
                ..request.trigger
            };
            trigger.starts_at.get_or_insert(start);
            definitions
                .triggers
                .insert(trigger.job_key.clone(), trigger);
        }
        Ok(definitions)
    })
}
