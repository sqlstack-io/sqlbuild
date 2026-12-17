//! Register the lint functions and classes.

use crate::rules::_helpers::checking::lint::format_sql_json;
use crate::rules::_helpers::checking::lint::lint_sql_json;
use crate::rules::_helpers::checking::lint::prepare_lint_sql;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;
use sqlbuild_python_project::compiled_views::main::compiled_models::register_relation_keys::register_relation_keys;

/// Register the lint functions and classes.
pub fn register_lint(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [lint_sql_json, prepare_lint_sql, format_sql_json]);
    register_relation_keys(module)
}
