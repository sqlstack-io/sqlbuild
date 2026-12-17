//! Register the selection functions and classes.

use crate::rules::_helpers::configuration::selection::rule_selected;
use crate::rules::_helpers::configuration::selection::selected_rule_codes;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the selection functions and classes.
pub fn register_selection(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [selected_rule_codes, rule_selected]);
    Ok(())
}
