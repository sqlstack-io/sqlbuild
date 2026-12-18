//! Register the relation fingerprint functions and classes.

use crate::lineage::_helpers::graph::relation_fingerprint::relation_lineage_fingerprint;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the relation fingerprint functions and classes.
pub fn register_relation_fingerprint(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [wrap_pyfunction!(relation_lineage_fingerprint, module)?],
    )?;
    Ok(())
}
