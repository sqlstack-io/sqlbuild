//! Register the project functions and classes.

use crate::compile_driver::_helpers::setup::project::build_project_graph_with_analysis_selection;
use crate::compile_driver::main::setup::build_compiled_project::build_compiled_project;
use crate::compile_driver::main::setup::build_project_graph::build_project_graph;
use crate::compile_driver::models::CompiledProjectRequest;
use pyo3::prelude::{Bound, PyAny, PyModule, PyModuleMethods, PyResult, Python};
use pyo3::types::PyDict;
use pyo3::{pyfunction, wrap_pyfunction};
use sqlbuild_python_base::boundary::models::KeywordArguments;

/// Build one compiled project with adapter defaults and target validation applied.
#[pyfunction]
#[pyo3(name = "build_compiled_project", signature = (**options))]
fn build_compiled_project_keywords<'py>(
    py: Python<'py>,
    options: Option<Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let arguments: KeywordArguments<'py> = KeywordArguments::read(
        py,
        "build_compiled_project",
        options,
        (
            &["discovered_inputs", "adapter"],
            &[
                "selected_target",
                "no_sql_validation",
                "skip_column_inference",
                "column_lineage_mode",
                "cli_vars",
                "external_sql_reference_resolver",
                "resolved_connection",
                "analysis_selection",
                "source_lexical_syntax",
            ],
        ),
    )?;
    build_compiled_project(py, CompiledProjectRequest::read(&arguments)?)
}

/// Register the project functions and classes.
pub fn register_project(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(build_compiled_project_keywords, module)?)?;
    module.add_function(wrap_pyfunction!(
        build_project_graph_with_analysis_selection,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(build_project_graph, module)?)
}
