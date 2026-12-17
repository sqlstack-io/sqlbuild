//! Discover, compile and validate the project into one `CompileAnalysis`.

use crate::compile_driver::_helpers::stages::analysis::analyze;
use crate::compile_driver::models::AnalysisOptions;
use pyo3::prelude::{Bound, PyAny, PyResult};

/// Discover, compile and validate the project into one `CompileAnalysis`.
pub fn analyze_compile_project<'py>(options: AnalysisOptions<'py>) -> PyResult<Bound<'py, PyAny>> {
    analyze(options)
}
