//! Register the run lint functions and classes.

use crate::rules::_helpers::lint::run_lint::collect_lint_project_files;
use crate::rules::_helpers::lint::run_lint::run_lint;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the run lint functions and classes.
pub fn register_run_lint(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [run_lint, collect_lint_project_files]);
    Ok(())
}
