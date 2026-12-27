//! `checked_contracts`: an execution command stops on the model contract errors `sqb compile` reports.

use crate::compile_driver::_helpers::setup::pipeline::reject_errors;
use crate::compile_driver::constants::CONTRACTS_PHASE;
use crate::compile_driver::main::setup::failed_progress::failed_progress;
use crate::compile_driver::main::setup::progress::progress;
use crate::compile_driver::main::stages::monotonic::monotonic;
use pyo3::prelude::{Bound, PyAny, PyResult, Python};
use sqlbuild_python_base::build_progress::models::PhaseProgress;
use sqlbuild_python_base::native_host::models::Dialect;
use sqlbuild_python_base::native_host::types::Syntax;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_project::contracts::main::evaluate_model_contracts::evaluate_model_contracts;

/// Check `project`'s model contracts as `sqb compile` does, raising one `CompileInputError` for their errors.
pub fn checked_contracts<'py>(
    project: &Bound<'py, PyAny>,
    adapter: &Bound<'py, PyAny>,
    (options, on_progress): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
) -> PyResult<()> {
    let py: Python<'py> = project.py();
    progress(on_progress, PhaseProgress::started(CONTRACTS_PHASE))?;
    let started: f64 = monotonic(py)?;
    let dialect: Bound<'py, PyAny> = native_field(adapter, "sql_analysis_dialect_name")?;
    let evaluated: PyResult<Bound<'py, PyAny>> = Dialect::of(adapter)
        .and_then(|syntax| syntax.syntax_value("default_table_promotion_mode"))
        .and_then(|mode| evaluate_model_contracts(py, project, Some(&dialect), Some(&mode)));
    let seconds: f64 = monotonic(py)? - started;
    let result: Bound<'py, PyAny> =
        failed_progress(on_progress, (CONTRACTS_PHASE, seconds), evaluated)?;
    reject_errors(
        &native_field(&result, "diagnostics")?,
        options,
        (on_progress, CONTRACTS_PHASE, seconds),
    )?;
    progress(
        on_progress,
        PhaseProgress::ended(CONTRACTS_PHASE, seconds, String::new()),
    )
}
