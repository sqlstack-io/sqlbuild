//! Register the staleness functions and classes.

use crate::planner_identity::_helpers::staleness::StalenessInputs;
use crate::planner_identity::_helpers::staleness::classify_selection_staleness_warnings;
use crate::planner_identity::main::build_stale_out_of_selection_warnings::build_stale_out_of_selection_warnings;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult, Python};
use pyo3::pyfunction;
use pyo3::types::{PyDict, PyTuple};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::boundary::models::KeywordArguments;

/// Register the staleness functions and classes.
pub fn register_staleness(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(
        build_stale_out_of_selection_warnings_keywords,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(
        classify_selection_staleness_warnings,
        module
    )?)
}

/// Warn for selected models stale through changed upstreams outside the run set.
#[pyfunction]
#[pyo3(name = "build_stale_out_of_selection_warnings", signature = (**options))]
pub(crate) fn build_stale_out_of_selection_warnings_keywords<'py>(
    py: Python<'py>,
    options: Option<Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyTuple>> {
    let arguments: KeywordArguments<'py> = KeywordArguments::read(
        py,
        "build_stale_out_of_selection_warnings",
        options,
        (
            &[
                "original_scope",
                "execution_scope",
                "changes",
                "snapshot",
                "version_identities",
                "source_freshness",
            ],
            &["include_sources", "model_changes_complete"],
        ),
    )?;
    let include_sources: bool =
        !arguments.passed("include_sources")? || arguments.flag("include_sources")?;
    let inputs = StalenessInputs {
        original_scope: arguments.value("original_scope")?,
        changes: arguments.value("changes")?,
        snapshot: arguments.value("snapshot")?,
        identities: arguments.value("version_identities")?,
        model_changes_complete: arguments.flag("model_changes_complete")?,
    };
    build_stale_out_of_selection_warnings(
        &inputs,
        &arguments.value("execution_scope")?,
        &arguments.value("source_freshness")?,
        include_sources,
    )
}
