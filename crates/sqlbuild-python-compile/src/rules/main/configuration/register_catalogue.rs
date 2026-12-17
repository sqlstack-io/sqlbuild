//! Register the catalogue functions and classes.

use crate::rules::_helpers::configuration::catalogue::resolve_rule_ignore_selectors;
use crate::rules::_helpers::configuration::catalogue::select_catalogue_rules;
use crate::rules::main::configuration::build_rule_catalogue::build_rule_catalogue;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the catalogue functions and classes.
pub fn register_catalogue(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            build_rule_catalogue,
            select_catalogue_rules,
            resolve_rule_ignore_selectors
        ]
    );
    Ok(())
}
