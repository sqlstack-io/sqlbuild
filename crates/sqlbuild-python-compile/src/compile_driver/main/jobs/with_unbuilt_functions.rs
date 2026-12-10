//! The plan with what decided whether it builds functions, and the functions it leaves out.

use pyo3::prelude::{Bound, PyAny, PyResult};

use crate::compile_driver::_helpers::jobs::build_functions_sources;
use crate::compile_driver::models::UnbuiltFunctions;

/// `plan_output` with its `build_functions` sources and left-out function names in its metadata.
#[inline]
pub fn with_unbuilt_functions<'py>(
    plan_output: Bound<'py, PyAny>,
    unbuilt: &UnbuiltFunctions<'py>,
) -> PyResult<Bound<'py, PyAny>> {
    build_functions_sources::with_build_functions_sources(plan_output, unbuilt)
}
