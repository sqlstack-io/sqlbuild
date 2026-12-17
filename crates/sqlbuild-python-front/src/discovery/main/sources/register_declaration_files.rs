//! Register the declaration files functions and classes.

use crate::discovery::_helpers::snapshots::native_classes::NativeDiscoverySession;
use crate::discovery::_helpers::sources::declaration_files::parse_declaration_contents;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the declaration files functions and classes.
pub fn register_declaration_files(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<NativeDiscoverySession>()?;
    add_functions!(module, [parse_declaration_contents]);
    Ok(())
}
