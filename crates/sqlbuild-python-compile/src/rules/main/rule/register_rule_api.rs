//! Register the rule api functions and classes.

use crate::rules::_helpers::rule::rule_api::finding_position;
use crate::rules::_helpers::rule::rule_api::project_tree_paths;
use crate::rules::_helpers::rule::rule_api::rule_option_toml_value;
use crate::rules::_helpers::rule::rule_api::validate_project_relative;
use crate::rules::_helpers::rule::rule_dispatch::evaluate_custom_rules;
use crate::rules::_helpers::rule::rule_dispatch::evaluate_native_rules;
use crate::rules::_helpers::rule::rule_dispatch::evaluate_project_rules;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the rule api functions and classes.
pub fn register_rule_api(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(evaluate_custom_rules, module)?,
            wrap_pyfunction!(evaluate_native_rules, module)?,
            wrap_pyfunction!(evaluate_project_rules, module)?,
            wrap_pyfunction!(finding_position, module)?,
            wrap_pyfunction!(rule_option_toml_value, module)?,
            wrap_pyfunction!(validate_project_relative, module)?,
            wrap_pyfunction!(project_tree_paths, module)?,
        ],
    )?;
    Ok(())
}
