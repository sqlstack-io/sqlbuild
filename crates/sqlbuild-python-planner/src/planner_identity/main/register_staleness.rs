//! Register the staleness functions and classes.

use crate::planner_identity::_helpers::staleness::classify_selection_staleness_warnings;
use crate::planner_identity::main::build_stale_out_of_selection_warnings::build_stale_out_of_selection_warnings;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use pyo3::types::PyTuple;
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::python_entry;

/// Register the staleness functions and classes.
pub fn register_staleness(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(
        classify_selection_staleness_warnings,
        module
    )?)
}

const BUILD_STALE_OUT_OF_SELECTION_WARNINGS_OPTIONS: (&[&str], &[&str]) = (
    &[
        "original_scope",
        "execution_scope",
        "changes",
        "snapshot",
        "version_identities",
        "source_freshness",
    ],
    &["include_sources", "model_changes_complete"],
);

/// Warn for selected models stale through changed upstreams outside the run set.
#[python_entry("build_stale_out_of_selection_warnings", keywords = BUILD_STALE_OUT_OF_SELECTION_WARNINGS_OPTIONS)]
fn build_stale_out_of_selection_warnings_keywords<'py>(
    arguments: KeywordArguments<'py>,
) -> PyResult<Bound<'py, PyTuple>> {
    let include_sources: bool =
        !arguments.passed("include_sources")? || arguments.flag("include_sources")?;
    build_stale_out_of_selection_warnings(
        (
            &arguments.value("original_scope")?,
            &arguments.value("changes")?,
            &arguments.value("snapshot")?,
        ),
        (
            &arguments.value("version_identities")?,
            arguments.flag("model_changes_complete")?,
        ),
        (
            &arguments.value("execution_scope")?,
            &arguments.value("source_freshness")?,
        ),
        include_sources,
    )
}
