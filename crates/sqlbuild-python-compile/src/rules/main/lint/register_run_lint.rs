//! Register the run lint functions and classes.

use crate::rules::_helpers::lint::run_lint::collect_lint_project_files;
use crate::rules::_helpers::lint::run_lint::run_lint;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the run lint functions and classes.
pub fn register_run_lint(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(run_lint, module)?,
            wrap_pyfunction!(collect_lint_project_files, module)?,
        ],
    )?;
    Ok(())
}
