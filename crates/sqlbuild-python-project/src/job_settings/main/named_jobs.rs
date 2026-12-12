//! The jobs a command's selectors name, in the order named.

use crate::job_settings::_helpers::job_catalog::ordered_jobs;
use crate::job_settings::_helpers::job_catalog::selectable_catalog;
use pyo3::prelude::{PyResult, Python};

/// The jobs `selectors` name, as `job:<name>` or a bare job name, each once in the order named; none outside a command.
pub fn named_jobs(py: Python<'_>, selectors: &[String]) -> PyResult<Vec<String>> {
    Ok(selectable_catalog(py)?
        .map(|catalog| ordered_jobs(selectors, &catalog))
        .unwrap_or_default())
}
