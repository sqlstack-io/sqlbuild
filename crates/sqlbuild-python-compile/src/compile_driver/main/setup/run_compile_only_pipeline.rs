//! Compile a project for consumers that construct their own focused plans.

use crate::compile_driver::main::setup::compile_project_phase::compile_project_phase;
use pyo3::prelude::{Bound, PyAny, PyResult, Python};
use pyo3::types::PyFloat;
use sqlbuild_python_base::records::main::construct::new_record::new_record;
use sqlbuild_python_base::records::main::construct::new_record_with::new_record_with;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::RecordId;

/// Compile a project for consumers that construct their own focused plans.
pub fn run_compile_only_pipeline<'py>(
    (discovered_inputs, adapter): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    options: &Bound<'py, PyAny>,
    on_progress: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = adapter.py();
    let compiled: Bound<'py, PyAny> =
        compile_project_phase((discovered_inputs, adapter), options, on_progress)?;
    new_record_with(
        py,
        RecordId::CompilePipelineResult,
        &[
            ("project", native_field(&compiled, "project")?),
            (
                "plan_output",
                new_record(py, RecordId::PlanOutput, (), None)?,
            ),
            (
                "compile_seconds",
                native_field(&compiled, "compile_seconds")?,
            ),
            ("planning_seconds", PyFloat::new(py, 0.0).into_any()),
        ],
    )
}
