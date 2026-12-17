//! Wrap a focused command projection in the established pipeline envelope.

use pyo3::prelude::{Bound, PyAny, PyResult};
use pyo3::types::PyFloat;
use sqlbuild_python_base::records::main::construct::new_record_with::new_record_with;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::RecordId;

/// Wrap a focused command projection in the established pipeline envelope.
pub fn build_static_pipeline_result<'py>(
    context: &Bound<'py, PyAny>,
    plan_output: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    new_record_with(
        context.py(),
        RecordId::CompilePipelineResult,
        &[
            ("project", native_field(context, "project")?),
            ("plan_output", plan_output.clone()),
            ("compile_seconds", native_field(context, "compile_seconds")?),
            (
                "planning_seconds",
                PyFloat::new(context.py(), 0.0).into_any(),
            ),
        ],
    )
}
