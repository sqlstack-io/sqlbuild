//! Register the normalization functions and classes.

use crate::analysis::_helpers::normalization::binding_diagnostics;
use crate::analysis::_helpers::normalization::normalize_analysis_sqls;
use crate::analysis::_helpers::normalization::normalize_dialect_sql;
use crate::analysis::main::normalize_analysis_sql::normalize_analysis_sql;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the normalization functions and classes.
pub fn register_normalization(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            normalize_analysis_sql,
            normalize_dialect_sql,
            normalize_analysis_sqls,
            binding_diagnostics
        ]
    );
    Ok(())
}
