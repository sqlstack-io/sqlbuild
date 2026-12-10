//! The functions a planned build leaves out under `build_functions = false`.

use pyo3::prelude::{Bound, PyAny, PyResult};

use crate::compile_driver::_helpers::jobs::build_functions_sources;
use crate::compile_driver::models::{PlannedJobSettings, UnbuiltFunctions};

/// The project's functions the build leaves out: `--no-functions`, else each function's job, else the configuration.
#[inline]
pub fn unbuilt_functions<'py>(
    project: &Bound<'py, PyAny>,
    job_settings: Option<&PlannedJobSettings>,
    options: &Bound<'py, PyAny>,
) -> PyResult<UnbuiltFunctions<'py>> {
    build_functions_sources::unbuilt_functions(project, job_settings, options)
}
