//! Discover, compile and validate the project into one `CompileAnalysis`.

use crate::compile_driver::_helpers::stages::analysis::{AnalysisOptions, analyze};
use pyo3::IntoPyObject;
use pyo3::prelude::{Bound, PyAny, PyResult, Python};
use pyo3::types::PyBool;
use sqlbuild_python_base::records::main::construct::enum_member::enum_member;
use sqlbuild_python_base::records::main::construct::new_record::new_record;
use sqlbuild_python_base::records::main::construct::new_record_with::new_record_with;
use sqlbuild_python_base::records::types::RecordId;
use std::path::Path;

/// Discover, compile and validate the project in `project_dir` into one `CompileAnalysis`, with SQL validation on, no target or variables, and column lineage off.
pub fn analyze_compile_project<'py>(
    py: Python<'py>,
    project_dir: &Path,
    no_cache: bool,
) -> PyResult<Bound<'py, PyAny>> {
    analyze(AnalysisOptions {
        project_dir: project_dir.into_pyobject(py)?,
        no_sql_validation: PyBool::new(py, false).to_owned().into_any(),
        selected_target: py.None().into_bound(py),
        lineage_mode: enum_member(py, RecordId::CompileLineageMode, "NONE")?,
        cli_vars: py.None().into_bound(py),
        profile_flags: new_record(py, RecordId::CompileProfileFlags, (), None)?,
        analysis_selection: new_record_with(
            py,
            RecordId::CompileAnalysisSelection,
            &[("no_cache", PyBool::new(py, no_cache).to_owned().into_any())],
        )?,
        status: py.None().into_bound(py),
        prepared_artifacts: py.None().into_bound(py),
        include_node_identities: true,
        verbose: false,
    })
}
