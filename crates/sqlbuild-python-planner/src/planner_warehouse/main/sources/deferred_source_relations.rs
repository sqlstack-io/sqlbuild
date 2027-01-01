//! The other target's relation of each deferred source selected SQL reads.

use crate::planner_warehouse::_helpers::sources::source_deferral;
use pyo3::prelude::{Bound, PyAny, PyResult};
use std::collections::HashMap;

/// The other target's relation of each deferred source `selected_keys` read, by source name.
#[inline]
pub fn deferred_source_relations<'py>(
    selection: (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    configs: (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    deferral: &Bound<'py, PyAny>,
    dialect: &Bound<'py, PyAny>,
) -> PyResult<HashMap<String, String>> {
    source_deferral::deferred_source_relations(selection, configs, deferral, dialect)
}
