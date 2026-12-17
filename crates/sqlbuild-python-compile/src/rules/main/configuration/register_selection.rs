//! Register the selection functions and classes.

use crate::rules::_helpers::configuration::selection::rule_selected;
use crate::rules::_helpers::configuration::selection::selected_rule_codes;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the selection functions and classes.
pub fn register_selection(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(selected_rule_codes, module)?,
            wrap_pyfunction!(rule_selected, module)?,
        ],
    )?;
    Ok(())
}
