//! The providers the sensors a target publishes and the project's calendars inject, read as their ticks resolve them.

use std::collections::BTreeMap;
use std::path::Path;

use pyo3::exceptions::PyException;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use serde_json::Value;
use sqlbuild_python_base::boundary::main::imported::imported;
use sqlbuild_python_base::orchestration_reads::models::AuthoredSensor;
use sqlbuild_python_front::discovery::main::python_files::discover_provider_classes::discover_provider_classes;
use sqlbuild_python_front::discovery::main::python_files::provider_by_name::provider_by_name;
use sqlbuild_python_front::discovery::main::python_files::provider_usages::provider_usages;
use sqlbuild_python_front::discovery::models::SecretPolicy;

use crate::native_host::_helpers::orchestration_triggers::orchestration_consumers;

/// Each provider's sensor and calendar consumers, as `{kind, name}`, leaving out any whose parameters don't resolve.
pub fn orchestration_provider_usages<'py>(
    py: Python<'py>,
    project_dir: &Path,
    (sensors, calendars, target): (
        &[AuthoredSensor],
        &BTreeMap<String, Bound<'py, PyAny>>,
        &str,
    ),
) -> PyResult<BTreeMap<String, Vec<Value>>> {
    let called: Vec<(Value, Bound<'py, PyAny>, &str)> =
        orchestration_consumers(py, (sensors, calendars, target))?;
    let mut used_by: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    if called.is_empty() {
        return Ok(used_by);
    }
    let providers = discover_provider_classes(
        imported(py, "pathlib", "Path")?.call1((project_dir,))?,
        SecretPolicy::Defer.name(),
    )?;
    let by_name = provider_by_name(&providers)?;
    for (consumer, function, own) in called {
        let usages = match provider_usages(&function, &by_name) {
            Ok(usages) => usages,
            Err(error) if error.is_instance_of::<PyException>(py) => continue,
            Err(error) => return Err(error),
        };
        for usage in usages.try_iter()? {
            let usage = usage?;
            if usage.getattr("parameter_name")?.extract::<String>()? == own {
                continue;
            }
            let provider: String = usage.getattr("provider_name")?.extract()?;
            used_by.entry(provider).or_default().push(consumer.clone());
        }
    }
    Ok(used_by)
}
