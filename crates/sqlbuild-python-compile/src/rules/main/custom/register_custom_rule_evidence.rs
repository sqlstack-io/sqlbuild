//! Register the custom rule evidence functions and classes.

use crate::rules::_helpers::custom::custom_rule_evidence::allowed_custom_rule_import_binding;
use crate::rules::_helpers::custom::custom_rule_evidence::custom_rule_implementation_fingerprint;
use crate::rules::_helpers::custom::custom_rule_evidence::custom_rule_import_closure;
use crate::rules::_helpers::custom::custom_rule_evidence::custom_rule_test_evidence;
use crate::rules::_helpers::custom::custom_rule_evidence::verify_custom_rules;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the custom rule evidence functions and classes.
pub fn register_custom_rule_evidence(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            allowed_custom_rule_import_binding,
            verify_custom_rules,
            custom_rule_import_closure,
            custom_rule_implementation_fingerprint,
            custom_rule_test_evidence
        ]
    );
    Ok(())
}
