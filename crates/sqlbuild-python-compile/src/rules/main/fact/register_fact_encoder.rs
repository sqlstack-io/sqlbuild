//! Register the fact encoder functions and classes.

use crate::rules::_helpers::fact::fact_encoder::fact_error_digest;
use crate::rules::_helpers::fact::fact_encoder::fact_value_digest;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the fact encoder functions and classes.
pub fn register_fact_encoder(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [fact_value_digest, fact_error_digest]);
    Ok(())
}
