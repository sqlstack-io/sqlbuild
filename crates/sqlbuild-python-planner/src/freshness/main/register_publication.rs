//! Register the publication functions and classes.

use crate::freshness::_helpers::publication::append_eligible_direct_source_freshness_records;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the publication functions and classes.
pub fn register_publication(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [append_eligible_direct_source_freshness_records]);
    Ok(())
}
