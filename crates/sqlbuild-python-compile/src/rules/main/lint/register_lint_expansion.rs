//! Register the lint expansion functions and classes.

use crate::rules::_helpers::lint::lint_expansion::build_lint_expansion_context;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the lint expansion functions and classes.
pub fn register_lint_expansion(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [wrap_pyfunction!(build_lint_expansion_context, module)?],
    )?;
    Ok(())
}
