//! Register the module digests functions and classes.

use crate::macro_bridge::_helpers::module_digests::digest_module_files;
use crate::macro_bridge::_helpers::module_digests::module_digests_metadata;
use crate::macro_bridge::_helpers::module_digests::unchanged_module_digests;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the module digests functions and classes.
pub fn register_module_digests(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(digest_module_files, module)?,
            wrap_pyfunction!(module_digests_metadata, module)?,
            wrap_pyfunction!(unchanged_module_digests, module)?,
        ],
    )?;
    Ok(())
}
