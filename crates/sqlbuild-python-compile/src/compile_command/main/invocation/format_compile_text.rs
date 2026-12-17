//! The human-readable compile report.

use crate::compile_command::_helpers::invocation::report;
use crate::compile_command::models::CompileTextOptions;
use pyo3::prelude::{Bound, PyAny, PyResult};
use pyo3::types::PyString;

/// The human-readable compile report of a compiled graph, what the compile wrote, its column lineage and diagnostics, the selected keys (`None` for the whole project), the lineage mode (`None` for `fast`), and whether a manifest was requested and SQL validation ran.
#[inline]
pub fn format_compile_text<'py>(
    (graph, written, lineage): (&Bound<'py, PyAny>, &Bound<'py, PyAny>, &Bound<'py, PyAny>),
    (diagnostics, selected_keys, lineage_mode): (
        &Bound<'py, PyAny>,
        &Bound<'py, PyAny>,
        &Bound<'py, PyAny>,
    ),
    (manifest, sql_validation_enabled): (bool, bool),
    options: &CompileTextOptions,
) -> PyResult<Bound<'py, PyString>> {
    report::format_compile_text(
        (graph, written, lineage),
        (diagnostics, selected_keys, lineage_mode),
        (manifest, sql_validation_enabled),
        options,
    )
}
