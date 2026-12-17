//! Register the freshness observe functions and classes.

use crate::freshness::_helpers::freshness_observe::observe_source_freshness_json;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the freshness observe functions and classes.
pub fn register_freshness_observe(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [observe_source_freshness_json]);
    Ok(())
}
