//! A discovered project compiled for one target, as a location compiles it.

use pyo3::prelude::{Bound, PyAny, PyResult, Python};
use sqlbuild_python_base::records::main::construct::new_record_with::new_record_with;
use sqlbuild_python_base::records::types::RecordId;

use crate::compile_driver::main::setup::compiled_phase::compiled_phase;

/// The compiled phase of `discovered`, with its `adapter`, for `target`, with a run's variables when it carries them.
pub fn target_compiled_phase<'py>(
    (discovered, adapter): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    target: &Bound<'py, PyAny>,
    vars: Option<&Bound<'py, PyAny>>,
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = target.py();
    let mut options: Vec<(&str, Bound<'py, PyAny>)> = vec![("selected_target", target.clone())];
    if let Some(vars) = vars {
        options.push(("cli_vars", vars.clone()));
    }
    let options = new_record_with(py, RecordId::CompilePipelineOptions, &options)?;
    compiled_phase(
        (discovered, adapter),
        &options,
        &py.None().into_bound(py),
        None,
    )
}
