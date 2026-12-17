//! Register the guidance functions and classes.

use crate::rules::main::configuration::format_rule::format_rule;
use crate::rules::main::configuration::install_rules_skills::install_rules_skills;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the guidance functions and classes.
pub fn register_guidance(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(format_rule, module)?,
            wrap_pyfunction!(install_rules_skills, module)?,
        ],
    )?;
    Ok(())
}
