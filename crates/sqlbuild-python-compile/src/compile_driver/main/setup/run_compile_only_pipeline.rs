//! Compile a project for consumers that construct their own focused plans.

use crate::compile_driver::main::setup::build_static_pipeline_result::build_static_pipeline_result;
use crate::compile_driver::main::setup::compile_project_phase::compile_project_phase;
use pyo3::prelude::{Bound, PyAny, PyResult, Python};
use sqlbuild_python_base::records::main::construct::new_record::new_record;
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
    build_static_pipeline_result(&compiled, &new_record(py, RecordId::PlanOutput, (), None)?)
}
