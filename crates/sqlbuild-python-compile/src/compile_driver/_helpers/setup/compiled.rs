//! The finished compile as an invocation phase, with the models it compiled.

use crate::compile_driver::_helpers::setup::pipeline::{COMPILE_PHASE, reject_compile_errors};
use crate::compile_driver::main::setup::failed_progress::failed_progress;
use crate::compile_driver::main::setup::progress::progress;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::types::PyTupleMethods;
use sqlbuild_python_base::build_progress::models::PhaseProgress;
use sqlbuild_python_base::invocation_phases::constants::COMPILED_PHASE;
use sqlbuild_python_base::invocation_phases::models::InvocationPhase;
use sqlbuild_python_base::native_host::main::publish_invocation_phase::publish_invocation_phase;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_project::compiled_views::models::NativeProjectView;

/// Publish the compile of `project`, which took `seconds`; a project that is not a native view has no model count.
pub(crate) fn publish_compiled(project: &Bound<'_, PyAny>, seconds: f64) -> PyResult<()> {
    let py = project.py();
    let count: Option<i64> = match project.cast::<NativeProjectView>() {
        Ok(view) => {
            Some(i64::try_from(view.borrow().models(py).bind(py).len()).unwrap_or(i64::MAX))
        }
        Err(_) => None,
    };
    publish_invocation_phase(
        py,
        &InvocationPhase {
            phase: COMPILED_PHASE,
            duration_ms: Some(seconds * 1000.0),
            count,
            ..InvocationPhase::default()
        },
    )
}

/// End the compile phase: failed when it raised or found errors, else publish it with its model count.
pub(crate) fn accept_compiled<'py>(
    compiled: PyResult<Bound<'py, PyAny>>,
    options: &Bound<'py, PyAny>,
    (on_progress, seconds): (&Bound<'py, PyAny>, f64),
) -> PyResult<Bound<'py, PyAny>> {
    let project: Bound<'py, PyAny> =
        failed_progress(on_progress, (COMPILE_PHASE, seconds), compiled)?;
    reject_compile_errors(&project, options, (on_progress, seconds))?;
    publish_compiled(&project, seconds)?;
    let count: usize = native_field(&project, "models")?.len()?;
    let noun: &str = if count == 1 { "model" } else { "models" };
    progress(
        on_progress,
        PhaseProgress::ended(COMPILE_PHASE, seconds, format!("{count} {noun}")),
    )?;
    Ok(project)
}
