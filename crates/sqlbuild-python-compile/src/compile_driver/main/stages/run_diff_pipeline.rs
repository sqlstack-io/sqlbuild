//! Compile both environments and resolve selected diffable model names.

use crate::compile_driver::_helpers::stages::diff::diff_model_names;
use crate::compile_driver::main::setup::build_compiled_project::build_compiled_project;
use crate::compile_driver::models::CompiledProjectRequest;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::PyTuple;

/// Compile both environments and resolve selected diffable model names.
pub fn run_diff_pipeline<'py>(
    (discovered_inputs, adapter, resolved_connection): (
        &Bound<'py, PyAny>,
        &Bound<'py, PyAny>,
        &Bound<'py, PyAny>,
    ),
    (from_target, to_target): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    (select, exclude): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    (cli_vars, external_sql_reference_resolver, no_sql_validation): (
        Option<&Bound<'py, PyAny>>,
        Option<&Bound<'py, PyAny>>,
        bool,
    ),
) -> PyResult<Bound<'py, PyTuple>> {
    let py: Python<'py> = adapter.py();
    let optional = |value: Option<&Bound<'py, PyAny>>| match value {
        Some(value) => value.clone().unbind(),
        None => py.None(),
    };
    let compile = |target: &Bound<'py, PyAny>| -> PyResult<Bound<'py, PyAny>> {
        let request: CompiledProjectRequest = CompiledProjectRequest {
            selected_target: target.extract()?,
            resolved_connection: resolved_connection.clone().unbind(),
            no_sql_validation,
            cli_vars: optional(cli_vars),
            external_sql_reference_resolver: optional(external_sql_reference_resolver),
            ..CompiledProjectRequest::of(discovered_inputs, adapter)?
        };
        build_compiled_project(py, request)
    };
    let left: Bound<'py, PyAny> = compile(from_target)?;
    let right: Bound<'py, PyAny> = compile(to_target)?;
    let names: Bound<'py, PyTuple> = diff_model_names(&right, select, exclude)?;
    PyTuple::new(py, [left, right, names.into_any()])
}
