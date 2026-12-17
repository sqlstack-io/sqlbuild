//! Register the rule cache functions and classes.

use crate::rules::_helpers::rule::rule_cache::encode_sql_rule_findings;
use crate::rules::_helpers::rule::rule_cache::load_sql_rule_cache;
use crate::rules::_helpers::rule::rule_cache::sql_file_rule_key;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the rule cache functions and classes.
pub fn register_rule_cache(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            sql_file_rule_key,
            load_sql_rule_cache,
            encode_sql_rule_findings
        ]
    );
    Ok(())
}
