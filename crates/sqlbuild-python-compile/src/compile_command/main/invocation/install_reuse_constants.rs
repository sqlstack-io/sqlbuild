//! Install the compile reuse constants that the Python reuse check reads.

use crate::compile_command::constants::EXCLUDED_ROOT_ATTRIBUTE;
use crate::compile_command::constants::EXCLUDED_ROOT_DIRECTORIES;
use crate::compile_command::constants::RACY_WINDOW_ATTRIBUTE;
use crate::compile_command::constants::RACY_WINDOW_NS;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use pyo3::types::PyFrozenSet;

/// Install the compile reuse constants that the Python reuse check reads.
pub fn install_reuse_constants(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add(RACY_WINDOW_ATTRIBUTE, RACY_WINDOW_NS)?;
    module.add(
        EXCLUDED_ROOT_ATTRIBUTE,
        PyFrozenSet::new(module.py(), EXCLUDED_ROOT_DIRECTORIES)?,
    )
}
