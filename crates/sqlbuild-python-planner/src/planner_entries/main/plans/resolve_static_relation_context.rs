//! Resolve canonical locations and source routing without warehouse inventory.

use crate::planner_entries::_helpers::entries::relations::planner_relations_context;
use crate::planner_entries::models::RelationsRequest;
use pyo3::prelude::{Bound, PyAny, PyResult, Python};
use pyo3::pyfunction;
use pyo3::types::PyDict;
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::native_host::models::Dialect;

/// Resolve canonical locations and source routing without warehouse inventory.
#[pyfunction]
#[pyo3(signature = (**kwargs))]
pub fn resolve_static_relation_context<'py>(
    py: Python<'py>,
    kwargs: Option<Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let args = KeywordArguments::read(
        py,
        "resolve_static_relation_context",
        kwargs,
        (
            &["project", "dialect", "scope"],
            &[
                "deferral",
                "project_config",
                "local_config",
                "relation_keys",
            ],
        ),
    )?;
    static_relation_context(
        (
            args.value("project")?,
            Dialect::passed(args.value("dialect")?)?,
            args.value("scope")?,
        ),
        args.value("deferral")?,
        (args.value("project_config")?, args.value("local_config")?),
        args.value("relation_keys")?,
    )
}

/// Canonical locations and source routing for one static command scope.
pub fn static_relation_context<'py>(
    (project, dialect, scope): (Bound<'py, PyAny>, Bound<'py, Dialect>, Bound<'py, PyAny>),
    deferral: Bound<'py, PyAny>,
    (project_config, local_config): (Bound<'py, PyAny>, Bound<'py, PyAny>),
    relation_keys: Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = project.py();
    planner_relations_context(RelationsRequest {
        project,
        dialect,
        reads: None,
        scope,
        deferral,
        project_config,
        local_config,
        known_source_columns: PyDict::new(py).into_any(),
        relation_keys,
    })
}
