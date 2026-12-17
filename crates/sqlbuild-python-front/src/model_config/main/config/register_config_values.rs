//! Register the config values functions and classes.

use crate::model_config::_helpers::config::config_values::config_bool;
use crate::model_config::_helpers::config::config_values::config_cursor_bound;
use crate::model_config::_helpers::config::config_values::config_int;
use crate::model_config::_helpers::config::config_values::config_string_tuple;
use crate::model_config::main::config::config_str::config_str;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the config values functions and classes.
pub fn register_config_values(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            config_str,
            config_bool,
            config_string_tuple,
            config_int,
            config_cursor_bound
        ]
    );
    Ok(())
}
