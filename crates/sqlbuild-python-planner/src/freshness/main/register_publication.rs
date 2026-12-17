//! Register the publication functions and classes.

use crate::freshness::_helpers::publication::append_eligible_direct_source_freshness_records;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the publication functions and classes.
pub fn register_publication(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [wrap_pyfunction!(
            append_eligible_direct_source_freshness_records,
            module
        )?],
    )?;
    Ok(())
}
