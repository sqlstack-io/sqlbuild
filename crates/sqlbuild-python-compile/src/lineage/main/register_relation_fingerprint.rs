//! Register the relation fingerprint functions and classes.

use crate::lineage::_helpers::graph::relation_fingerprint::relation_lineage_fingerprint;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the relation fingerprint functions and classes.
pub fn register_relation_fingerprint(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [relation_lineage_fingerprint]);
    Ok(())
}
