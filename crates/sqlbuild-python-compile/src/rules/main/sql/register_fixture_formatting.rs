//! Register the fixture formatting functions and classes.

use crate::rules::main::sql::format_redundant_fixture_nulls::format_redundant_fixture_nulls;
use pyo3::prelude::{Bound, PyAny, PyModule, PyModuleMethods, PyResult};
use pyo3::pyfunction;
use pyo3::types::PyDict;
use pyo3::wrap_pyfunction;

/// Register the fixture formatting functions and classes.
pub fn register_fixture_formatting(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(
        format_redundant_fixture_nulls_keywords,
        module
    )?)
}

/// `format_redundant_fixture_nulls` for Python callers.
#[pyfunction]
#[pyo3(name = "format_redundant_fixture_nulls", signature = (*, files, project_dir, discovered_inputs, sql_lexical_syntax))]
pub(crate) fn format_redundant_fixture_nulls_keywords<'py>(
    files: &Bound<'py, PyDict>,
    project_dir: &Bound<'py, PyAny>,
    discovered_inputs: &Bound<'py, PyAny>,
    sql_lexical_syntax: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyDict>> {
    format_redundant_fixture_nulls(files, project_dir, discovered_inputs, sql_lexical_syntax)
}
