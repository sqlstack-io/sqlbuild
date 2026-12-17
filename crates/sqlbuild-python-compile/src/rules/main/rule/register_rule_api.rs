//! Register the rule api functions and classes.

use crate::rules::_helpers::rule::rule_api::finding_position;
use crate::rules::_helpers::rule::rule_api::project_tree_paths;
use crate::rules::_helpers::rule::rule_api::rule_option_toml_value;
use crate::rules::_helpers::rule::rule_api::validate_project_relative;
use crate::rules::_helpers::rule::rule_dispatch::evaluate_custom_rules;
use crate::rules::_helpers::rule::rule_dispatch::evaluate_native_rules;
use crate::rules::_helpers::rule::rule_dispatch::evaluate_project_rules;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the rule api functions and classes.
pub fn register_rule_api(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            evaluate_custom_rules,
            evaluate_native_rules,
            evaluate_project_rules,
            finding_position,
            rule_option_toml_value,
            validate_project_relative,
            project_tree_paths
        ]
    );
    Ok(())
}
