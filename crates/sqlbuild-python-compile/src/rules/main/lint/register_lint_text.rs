//! Register the lint text functions and classes.

use crate::rules::_helpers::lint::lint_text::format_lint_sql_bodies;
use crate::rules::_helpers::lint::lint_text::named_declaration_role_kind;
use crate::rules::_helpers::lint::lint_text::neutralize_lint_interpolation;
use crate::rules::_helpers::lint::lint_text::reject_lint_suppressions;
use crate::rules::_helpers::lint::lint_text::restore_lint_interpolation;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the lint text functions and classes.
pub fn register_lint_text(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            neutralize_lint_interpolation,
            restore_lint_interpolation,
            format_lint_sql_bodies,
            named_declaration_role_kind,
            reject_lint_suppressions
        ]
    );
    Ok(())
}
