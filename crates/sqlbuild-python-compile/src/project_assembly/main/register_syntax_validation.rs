//! Register the syntax validation functions and classes.

use crate::project_assembly::_helpers::syntax_validation::hook_sql_statements;
use crate::project_assembly::_helpers::syntax_validation::opt_out_help;
use crate::project_assembly::main::validate_hook_sql_syntax::validate_hook_sql_syntax;
use crate::project_assembly::main::validate_sql_syntax::validate_sql_syntax;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the syntax validation functions and classes.
pub fn register_syntax_validation(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            opt_out_help,
            validate_hook_sql_syntax,
            validate_sql_syntax,
            hook_sql_statements
        ]
    );
    Ok(())
}
