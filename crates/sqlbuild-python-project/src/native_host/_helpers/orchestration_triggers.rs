//! Authored trigger controls and bounded calendars evaluated only in the location interpreter.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, TimeDelta, Utc};
use chrono_tz::Tz;
use dagnet_control::scheduler::constants::MAX_TICKS_PER_BATCH;
use dagnet_control::scheduler::models::Schedule;
use dagnet_cursor::algebra::main::parse_duration::parse_duration;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::{PyDict, PyDictMethods};
use serde_json::{Value, json};
use sqlbuild_analysis::graph::models::ProjectGraph;

use crate::graph::models::ProjectSelection;
use crate::project_snapshot::constants::{CALENDAR_CONSUMER, CALENDAR_EXTENSIONS, SENSOR_CONSUMER};
use sqlbuild_host::entries::models::UserCodeHost;
use sqlbuild_python_base::boundary::main::call_with::call_with;
use sqlbuild_python_base::boundary::main::imported::imported;
use sqlbuild_python_base::native_host::constants::CALENDAR_WINDOW_PARAMETER;
use sqlbuild_python_base::native_host::constants::SENSOR_CONTEXT_PARAMETER;
use sqlbuild_python_base::native_host::constants::SOURCE_NEW_DATA_CONDITION;
use sqlbuild_python_base::native_host::constants::SOURCE_STALE_CONDITION;
use sqlbuild_python_base::native_host::main::host_entry::host_entry;
use sqlbuild_python_base::orchestration_reads::models::AuthoredSensor;
use sqlbuild_python_front::discovery::main::python_files::discover_provider_classes::discover_provider_classes;
use sqlbuild_python_front::discovery::main::python_files::provider_by_name::provider_by_name;
use sqlbuild_python_front::discovery::main::python_files::provider_usages::provider_usages;
use sqlbuild_python_front::discovery::models::SecretPolicy;

/// Include project helpers and providers imported by the callback, not just its declaration.
pub(crate) fn calendar_sources(root: &std::path::Path) -> PyResult<String> {
    use sha2::{Digest, Sha256};
    use sqlbuild_cache::project_snapshot::main::{
        project_snapshot_rules::project_snapshot_rules,
        snapshot_project_files::snapshot_project_files, text_path::text_path,
    };
    let mut hash = Sha256::new();
    let mut stamps = snapshot_project_files(root, &project_snapshot_rules(Vec::new()));
    stamps.sort_unstable_by(|left, right| left.relative_path.cmp(&right.relative_path));
    for stamp in stamps {
        let path = text_path(&stamp.relative_path);
        if path
            .extension()
            .and_then(std::ffi::OsStr::to_str)
            .is_some_and(|ext| CALENDAR_EXTENSIONS.contains(&ext))
            && root.join(&path).is_file()
        {
            let bytes = std::fs::read(root.join(path))?;
            hash.update(stamp.relative_path.len().to_le_bytes());
            hash.update(stamp.relative_path.as_bytes());
            hash.update(bytes.len().to_le_bytes());
            hash.update(bytes);
        }
    }
    Ok(format!("{:x}", hash.finalize()))
}

pub(crate) fn calendar_session<'py>(
    py: Python<'py>,
    project_dir: &std::path::Path,
) -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyDict>)> {
    let providers = discover_provider_classes(
        imported(py, "pathlib", "Path")?.call1((project_dir,))?,
        SecretPolicy::Defer.name(),
    )?;
    let by_name = provider_by_name(&providers)?;
    let session = call_with(
        &host_entry(py, UserCodeHost::BuildProviderSession)?,
        &[
            ("discovered_providers", providers),
            (
                "allow_shared",
                pyo3::types::PyBool::new(py, false).to_owned().into_any(),
            ),
        ],
    )?;
    Ok((session, by_name))
}

fn horizon(value: &str) -> PyResult<TimeDelta> {
    let invalid = || {
        PyValueError::new_err(
            "calendar horizon must be a positive fixed duration using d, h, m or s, within datetime range",
        )
    };
    let digits = parse_duration(value).ok_or_else(invalid)?;
    if [&digits.years, &digits.months]
        .iter()
        .any(|digits| !digits.trim_start_matches('0').is_empty())
    {
        return Err(invalid());
    }
    let seconds = [
        (digits.days, 86_400_i64),
        (digits.hours, 3_600),
        (digits.minutes, 60),
        (digits.seconds, 1),
    ]
    .into_iter()
    .try_fold(0_i64, |total, (digits, factor)| {
        let digits = digits.parse::<i64>().map_err(|_| invalid())?;
        let seconds = digits.checked_mul(factor).ok_or_else(invalid)?;
        total.checked_add(seconds).ok_or_else(invalid)
    })?;
    TimeDelta::try_seconds(seconds).ok_or_else(invalid)
}

pub(crate) fn calendar_times(
    (authored, timezone): (&Bound<'_, PyAny>, &str),
    session: &Bound<'_, PyAny>,
    providers: &Bound<'_, PyDict>,
    (start, requested_end): (DateTime<Utc>, Option<DateTime<Utc>>),
) -> PyResult<(Schedule, DateTime<Utc>, u32)> {
    let py = authored.py();
    timezone
        .parse::<Tz>()
        .map_err(|_| PyValueError::new_err("calendar timezone must be an IANA timezone"))?;
    let duration = horizon(&authored.getattr("horizon")?.extract::<String>()?)?;
    let seconds = u32::try_from(duration.num_seconds())
        .map_err(|_| PyValueError::new_err("calendar horizon exceeds 4294967295 seconds"))?;
    let end = requested_end
        .or_else(|| start.checked_add_signed(duration))
        .ok_or_else(|| PyValueError::new_err("calendar horizon is out of datetime range"))?;
    let datetime = imported(py, "datetime", "datetime")?;
    let zone = imported(py, "zoneinfo", "ZoneInfo")?.call1((timezone,))?;
    let window = PyDict::new(py);
    for (name, instant) in [("start", start), ("end", end)] {
        window.set_item(
            name,
            datetime
                .call_method1("fromisoformat", (instant.to_rfc3339(),))?
                .call_method1("astimezone", (&zone,))?,
        )?;
    }
    let window = py
        .import("sqlbuild.orchestration")?
        .getattr("CalendarWindow")?
        .call((), Some(&window))?;
    let function = authored.getattr("function")?;
    let arguments = PyDict::new(py);
    arguments.set_item(CALENDAR_WINDOW_PARAMETER, window)?;
    for usage in provider_usages(&function, providers)?.try_iter()? {
        let usage = usage?;
        if usage.getattr("parameter_name")?.extract::<String>()? == CALENDAR_WINDOW_PARAMETER {
            continue;
        }
        arguments.set_item(
            usage.getattr("parameter_name")?,
            session.call_method1("get", (usage.getattr("provider_name")?,))?,
        )?;
    }
    let mut times: BTreeSet<DateTime<Utc>> = BTreeSet::new();
    for (index, time) in function
        .call((), Some(&arguments))?
        .try_iter()?
        .take(MAX_TICKS_PER_BATCH + 1)
        .enumerate()
    {
        if index == MAX_TICKS_PER_BATCH {
            return Err(PyValueError::new_err(format!(
                "calendar exceeds {MAX_TICKS_PER_BATCH} upcoming times"
            )));
        }
        let time = time?;
        if !time.is_instance(&datetime)? {
            return Err(PyValueError::new_err(
                "calendar times must be timezone-aware datetimes",
            ));
        }
        let time =
            DateTime::parse_from_rfc3339(&time.call_method0("isoformat")?.extract::<String>()?)
                .map_err(|_| {
                    PyValueError::new_err("calendar times must be timezone-aware datetimes")
                })?
                .with_timezone(&Utc);
        if time < start || time >= end {
            return Err(PyValueError::new_err(
                "calendar time lies outside its half-open evaluation window",
            ));
        }
        times.insert(time);
    }
    Ok((
        Schedule::Calendar {
            times,
            refresh_at: end - duration / 2,
        },
        end,
        seconds,
    ))
}

pub(crate) fn sensor_nodes(
    (graph, selected): (&ProjectGraph, &ProjectSelection),
    selectors: &[String],
    field: &str,
) -> PyResult<Value> {
    if selectors.is_empty() || selectors.iter().any(|value| value.trim().is_empty()) {
        return Err(PyValueError::new_err(format!(
            "{field} needs nonempty selectors"
        )));
    }
    let nodes: BTreeSet<String> = selected
        .node_keys(graph, selectors, &[])
        .map_err(|error| PyValueError::new_err(format!("{field}: {error}")))?;
    if nodes.is_empty() {
        return Err(PyValueError::new_err(format!(
            "{field} needs nonempty selectors"
        )));
    }
    if matches!(field, SOURCE_NEW_DATA_CONDITION | SOURCE_STALE_CONDITION)
        && nodes.iter().any(|key| !key.starts_with("source:"))
    {
        return Err(PyValueError::new_err(format!(
            "{field} must select only source nodes"
        )));
    }
    Ok(json!(nodes))
}

/// The sensors `target` publishes and the calendars, each as its Used by entry, its function and its own argument.
pub(crate) fn orchestration_consumers<'py>(
    py: Python<'py>,
    (sensors, calendars, target): (
        &[AuthoredSensor],
        &BTreeMap<String, Bound<'py, PyAny>>,
        &str,
    ),
) -> PyResult<Vec<(Value, Bound<'py, PyAny>, &'static str)>> {
    let mut called: Vec<(Value, Bound<'py, PyAny>, &'static str)> = Vec::new();
    for sensor in sensors {
        let published = sensor.targets.is_empty() || sensor.targets.iter().any(|t| t == target);
        if let (true, Some(name), Some(function)) = (published, &sensor.name, &sensor.function) {
            called.push((
                json!({ "kind": SENSOR_CONSUMER, "name": name }),
                function.bind(py).clone(),
                SENSOR_CONTEXT_PARAMETER,
            ));
        }
    }
    for (name, calendar) in calendars {
        called.push((
            json!({ "kind": CALENDAR_CONSUMER, "name": name }),
            calendar.getattr("function")?,
            CALENDAR_WINDOW_PARAMETER,
        ));
    }
    Ok(called)
}
