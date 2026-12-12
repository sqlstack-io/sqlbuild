//! The event a sensor's function is called with, as the record its condition's functions receive.

use pyo3::exceptions::PyValueError;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::{PyDict, PyDictMethods, PyModule, PyTuple};
use serde_json::Value;
use sqlbuild_orchestration::sensors::models::SensorEvent;

use crate::boundary::main::imported::imported;
use crate::boundary::main::json_value_to_python::json_value_to_python;
use crate::orchestration_reads::constants::{SENSOR_EVENTS_MODULE, SENSOR_KINDS_MODULE};

/// The event as the record its condition's functions receive, such as a `RunEvent`.
pub fn sensor_event_record<'py>(
    py: Python<'py>,
    event: Option<&SensorEvent>,
) -> PyResult<Bound<'py, PyAny>> {
    let Some(event) = event else {
        return Ok(py.None().into_bound(py));
    };
    let mut fields: Value =
        serde_json::to_value(event).map_err(|error| PyValueError::new_err(error.to_string()))?;
    let (class, kinds): (&str, &[(&str, &str)]) = match event {
        SensorEvent::Run { .. } => (
            "RunEvent",
            &[("status", "RunEventKind"), ("scope", "RunScope")],
        ),
        SensorEvent::Node { .. } => ("NodeEvent", &[("event", "NodeEventKind")]),
        SensorEvent::Check { .. } => ("CheckEvent", &[("status", "CheckEventKind")]),
        SensorEvent::SourceNewData { .. } => ("SourceNewDataEvent", &[]),
        SensorEvent::SourceStale { .. } => ("SourceStaleEvent", &[]),
        SensorEvent::Platform { .. } => ("PlatformEvent", &[("event", "PlatformEventKind")]),
    };
    if let Value::Object(map) = &mut fields {
        map.remove("kind");
    }
    let record = json_value_to_python(py, &fields)?.cast_into::<PyDict>()?;
    let kinds_module = py.import(SENSOR_KINDS_MODULE)?;
    for (field, kind) in kinds {
        if let Some(value) = record.get_item(field)? {
            record.set_item(field, kinds_module.getattr(*kind)?.call1((value,))?)?;
        }
    }
    let parse = imported(py, "datetime", "datetime")?.getattr("fromisoformat")?;
    if let Some(occurred_at) = record.get_item("occurred_at")? {
        record.set_item("occurred_at", parse.call1((occurred_at,))?)?;
    }
    let events = py.import(SENSOR_EVENTS_MODULE)?;
    tuples(py, &record, &["failed_nodes", "failed_checks"])?;
    root_failure_records(py, &record, &events)?;
    events.getattr(class)?.call((), Some(&record))
}

/// A run event's `root_failures` as a tuple of `RootFailure` records.
fn root_failure_records(
    py: Python<'_>,
    record: &Bound<'_, PyDict>,
    events: &Bound<'_, PyModule>,
) -> PyResult<()> {
    let Some(roots) = record.get_item("root_failures")? else {
        return Ok(());
    };
    let mut failures: Vec<Bound<'_, PyAny>> = Vec::new();
    for root in roots.try_iter()? {
        let root = root?.cast_into::<PyDict>()?;
        tuples(py, &root, &["blocked_jobs", "blocked_nodes"])?;
        failures.push(events.getattr("RootFailure")?.call((), Some(&root))?);
    }
    record.set_item("root_failures", PyTuple::new(py, failures)?)
}

/// Each list in `fields` of `record` as a tuple, as the frozen event records hold them.
fn tuples(py: Python<'_>, record: &Bound<'_, PyDict>, fields: &[&str]) -> PyResult<()> {
    for field in fields {
        if let Some(items) = record.get_item(*field)? {
            let items: Vec<Bound<'_, PyAny>> = items.try_iter()?.collect::<PyResult<_>>()?;
            record.set_item(*field, PyTuple::new(py, items)?)?;
        }
    }
    Ok(())
}
