//! Register DagNet's compute log, command output, lifecycle event and diagnostic bindings for SQLBuild.

use dagnet_python::bindings::main::register_bindings::register_bindings;
use pyo3::prelude::{Bound, PyModule, PyResult};

use crate::bindings::_helpers::shared_bindings::constants::SQLBUILD_HOST;

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    register_bindings(module, &SQLBUILD_HOST)
}
