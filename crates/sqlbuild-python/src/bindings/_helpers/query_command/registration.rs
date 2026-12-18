//! Register the native `sqb query`, `sqb preview` and `sqb dag` commands.

use pyo3::prelude::{Bound, PyModule, PyResult};

use crate::bindings::_helpers::preview_command::preview;
use crate::bindings::_helpers::query_command::dag;
use crate::bindings::_helpers::query_command::query;

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    query::register(module)?;
    preview::register(module)?;
    dag::register(module)
}
