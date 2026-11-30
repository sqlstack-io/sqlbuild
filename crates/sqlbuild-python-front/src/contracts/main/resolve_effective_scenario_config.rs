//! Resolve scenario config, a local run namespace replacing the project's.

use crate::contracts::_helpers::spec_resolution::override_or;
use pyo3::prelude::{Bound, PyAny, PyResult, Python};
use pyo3::pyfunction;
use sqlbuild_python_base::records::main::construct::new_record_with::new_record_with;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::RecordId;

/// Resolve scenario config, a local run namespace replacing the project's.
#[pyfunction]
#[pyo3(signature = (*, project_config, local_config))]
pub fn resolve_effective_scenario_config<'py>(
    project_config: &Bound<'py, PyAny>,
    local_config: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = project_config.py();
    let project: Bound<'py, PyAny> = native_field(project_config, "scenario")?;
    let local: Bound<'py, PyAny> = native_field(local_config, "scenario")?;
    new_record_with(
        py,
        RecordId::ScenarioConfig,
        &[(
            "run_namespace",
            override_or(
                native_field(&local, "run_namespace")?,
                native_field(&project, "run_namespace")?,
            ),
        )],
    )
}
