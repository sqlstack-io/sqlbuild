//! Register the effective config functions and classes.

use crate::contracts::_helpers::effective_config::effective_config_connection;
use crate::contracts::_helpers::effective_config::effective_config_target_fields;
use crate::contracts::_helpers::effective_config::effective_config_target_name;
use crate::contracts::main::effective_config_settings::effective_config_settings;
use crate::contracts::main::effective_config_vars::effective_config_vars;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the effective config functions and classes.
pub fn register_effective_config(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            effective_config_target_name,
            effective_config_target_fields,
            effective_config_vars,
            effective_config_connection,
            effective_config_settings
        ]
    );
    Ok(())
}
