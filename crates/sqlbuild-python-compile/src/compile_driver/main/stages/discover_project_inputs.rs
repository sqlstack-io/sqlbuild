//! Load all raw project inputs from disk before semantic resolution.

use crate::compile_driver::_helpers::stages::discovery::assembled_inputs;
use crate::compile_driver::_helpers::stages::discovery::lifecycle;
use crate::compile_driver::models::DiscoveryRequest;
use crate::frontier::main::produced::produced;
use crate::frontier::models::FrontierStage;
use pyo3::prelude::{Bound, PyAny, PyResult, Python};
use sqlbuild_python_base::boundary::main::within::within;
use sqlbuild_python_base::compile_driver::constants::PROJECT_DISCOVERIES;
use sqlbuild_python_base::compile_driver::main::count_stage::count_stage;
use sqlbuild_python_base::invocation_phases::constants::DISCOVERED_PHASE;
use sqlbuild_python_base::invocation_phases::main::phase_since::phase_since;
use sqlbuild_python_base::invocation_phases::main::start_phase::start_phase;
use sqlbuild_python_base::native_host::main::publish_invocation_phase::publish_invocation_phase;
use std::time::Instant;

/// Load all raw project inputs from disk before semantic resolution.
pub fn discover_project_inputs<'py>(
    py: Python<'py>,
    request: &DiscoveryRequest,
) -> PyResult<Bound<'py, PyAny>> {
    count_stage(py, PROJECT_DISCOVERIES, 1)?;
    let started: Instant = start_phase(py, DISCOVERED_PHASE)?;
    let discovered: Bound<'py, PyAny> = within(&lifecycle(py, "project_discovery")?, |_| {
        let assembled: Bound<'py, PyAny> =
            within(&lifecycle(py, "discovery_project_assembly")?, |_| {
                assembled_inputs(py, request)
            })?;
        produced(FrontierStage::DiscoveredProjectInputs, assembled)
    })?;
    publish_invocation_phase(py, &phase_since(DISCOVERED_PHASE, started))?;
    Ok(discovered)
}
