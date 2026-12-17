//! Register the template data functions and classes.

use crate::model_config::_helpers::config::template_data::expand_effective_vars;
use crate::model_config::_helpers::config::template_data::expand_template_data;
use crate::model_config::_helpers::config::template_data::record_template_reads;
use crate::model_config::_helpers::config::template_data::resolve_run_id;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the template data functions and classes.
pub fn register_template_data(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            expand_template_data,
            expand_effective_vars,
            record_template_reads,
            resolve_run_id
        ]
    );
    Ok(())
}
