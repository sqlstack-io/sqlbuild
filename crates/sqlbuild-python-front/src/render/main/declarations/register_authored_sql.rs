//! Register the authored sql functions and classes.

use crate::render::_helpers::declarations::authored_sql::expand_authored_sql_with_spans;
use crate::render::_helpers::declarations::authored_sql::expand_sql_with_spans;
use crate::render::_helpers::declarations::authored_sql::substitute_sql_vars_with_spans;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the authored sql functions and classes.
pub fn register_authored_sql(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            expand_authored_sql_with_spans,
            expand_sql_with_spans,
            substitute_sql_vars_with_spans
        ]
    );
    Ok(())
}
