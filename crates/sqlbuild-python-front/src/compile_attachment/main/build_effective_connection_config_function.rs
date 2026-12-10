//! `build_effective_connection_config` as a function of `module`.

use crate::compile_attachment::main::build_effective_connection_config::build_effective_connection_config;
use crate::contracts::models::ConnectionRole;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::{Bound, PyAny, PyResult};
use pyo3::pyfunction;

/// `build_effective_connection_config` as a function of `module`.
pub fn build_effective_connection_config_function<'py>(
    module: &pyo3::Bound<'py, pyo3::types::PyModule>,
) -> pyo3::PyResult<pyo3::Bound<'py, pyo3::types::PyCFunction>> {
    pyo3::wrap_pyfunction!(binding, module)
}

/// Build the effective connection config of `role` without compiling resources.
#[pyfunction]
#[pyo3(name = "build_effective_connection_config", signature = (*, discovered_inputs, selected_target = None, cli_vars = None, role = "writer"))]
fn binding<'py>(
    discovered_inputs: &Bound<'py, PyAny>,
    selected_target: Option<Bound<'py, PyAny>>,
    cli_vars: Option<Bound<'py, PyAny>>,
    role: &str,
) -> PyResult<Bound<'py, PyAny>> {
    let role: ConnectionRole = ConnectionRole::named(role)
        .ok_or_else(|| PyValueError::new_err(format!("unknown connection role {role:?}")))?;
    build_effective_connection_config(discovered_inputs, selected_target, cli_vars, role)
}
