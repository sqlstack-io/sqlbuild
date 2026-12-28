//! The Python node results of a build as the footer reads them, followed by `checks` (Python check results).

use crate::build_progress::_helpers::result_text::python_node_text;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_core::build_progress::models::PythonNodeText;

/// Each Python node result's text, then `checks`.
pub fn python_node_texts(
    python_node_results: Option<&Bound<'_, PyAny>>,
    checks: Vec<PythonNodeText>,
) -> PyResult<Vec<PythonNodeText>> {
    let mut python: Vec<PythonNodeText> = Vec::new();
    if let Some(results) = python_node_results {
        for node in results.try_iter()? {
            python.push(python_node_text(&node?)?);
        }
    }
    python.extend(checks);
    Ok(python)
}
