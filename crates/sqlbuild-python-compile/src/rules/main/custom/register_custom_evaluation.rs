//! Register the custom evaluation functions and classes.

use crate::rules::_helpers::custom::custom_evaluation::custom_rule_fact_digest;
use crate::rules::_helpers::custom::custom_host_columns::custom_host_declared_columns;
use crate::rules::_helpers::custom::custom_host_payload::CUSTOM_HOST_PAYLOAD_MAGIC;
use crate::rules::_helpers::custom::custom_host_payload::custom_host_payload;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use pyo3::types::PyBytes;
use sqlbuild_python_base::add_functions;

/// Register the custom evaluation functions and classes.
pub fn register_custom_evaluation(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [custom_host_payload, custom_host_declared_columns]);
    module.add(
        "CUSTOM_HOST_PAYLOAD_MAGIC",
        PyBytes::new(module.py(), CUSTOM_HOST_PAYLOAD_MAGIC),
    )?;
    add_functions!(module, [custom_rule_fact_digest]);
    Ok(())
}
