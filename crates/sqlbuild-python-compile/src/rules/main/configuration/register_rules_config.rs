//! Register the rules config functions and classes.

use crate::rules::main::configuration::load_rules_config::load_rules_config;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the rules config functions and classes.
pub fn register_rules_config(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [load_rules_config]);
    Ok(())
}
