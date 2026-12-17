//! Reuse collected columns and inspect only selected, unresolved table sources.

use crate::planner_warehouse::_helpers::sources::semantic_sources;
use pyo3::prelude::{Bound, PyAny, PyResult};
use pyo3::types::PyDict;

/// Reuse collected `columns` and inspect only selected, unresolved table sources through `reads`.
#[inline]
pub fn semantic_source_columns<'py>(
    project: &Bound<'py, PyAny>,
    reads: Bound<'py, PyAny>,
    (source_read_map, columns, selected_keys): (
        &Bound<'py, PyAny>,
        &Bound<'py, PyAny>,
        &Bound<'py, PyAny>,
    ),
) -> PyResult<Bound<'py, PyDict>> {
    semantic_sources::semantic_source_columns(
        project,
        reads,
        (source_read_map, columns, selected_keys),
    )
}
