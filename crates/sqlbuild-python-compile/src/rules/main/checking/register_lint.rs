//! Register the lint functions and classes.

use crate::rules::_helpers::checking::lint::format_sql_json;
use crate::rules::_helpers::checking::lint::lint_sql_json;
use crate::rules::_helpers::checking::lint::prepare_lint_sql;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;
use sqlbuild_python_project::compiled_views::main::compiled_models::register_relation_keys::register_relation_keys;

/// Register the lint functions and classes.
pub fn register_lint(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(lint_sql_json, module)?,
            wrap_pyfunction!(prepare_lint_sql, module)?,
            wrap_pyfunction!(format_sql_json, module)?,
        ],
    )?;
    register_relation_keys(module)
}
