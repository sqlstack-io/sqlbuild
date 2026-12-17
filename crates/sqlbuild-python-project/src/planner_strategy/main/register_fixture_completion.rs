//! Register the fixture completion functions and classes.

use crate::planner_strategy::_helpers::fixtures::fixture_completion::build_relation_fixture_completion;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the fixture completion functions and classes.
pub fn register_fixture_completion(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [wrap_pyfunction!(build_relation_fixture_completion, module)?],
    )?;
    Ok(())
}
