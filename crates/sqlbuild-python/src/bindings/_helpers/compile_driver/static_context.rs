//! The static command context of audit, check, seed and test commands: scope and relations.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::PyFrozenSet;
use sqlbuild_python_base::native_host::models::Dialect;

use sqlbuild_python_base::records::main::construct::new_record_with::new_record_with;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::RecordId;
use sqlbuild_python_compile::compile_driver::main::setup::compile_project_phase::compile_project_phase;
use sqlbuild_python_compile::compile_driver::main::setup::project_graph::project_graph;
use sqlbuild_python_compile::compile_driver::main::stages::build_deferred_locations::build_deferred_locations;
use sqlbuild_python_compile::compile_driver::main::stages::resolve_deferred_target_config::resolve_deferred_target_config;
use sqlbuild_python_compile::compile_driver::main::stages::unit_test_selectors_applied::unit_test_selectors_applied;
use sqlbuild_python_planner::planner_entries::main::plans::resolve_static_command_scope::resolve_static_command_scope;
use sqlbuild_python_planner::planner_entries::main::plans::resolve_static_relation_context::static_relation_context;
use sqlbuild_python_project::graph::main::python_nodes::run_selection_from_inputs::run_selection_from_inputs;

/// Locations of the deferred target's relations, when the options defer to one.
fn deferred_locations<'py>(
    (discovered, adapter): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    options: &Bound<'py, PyAny>,
    project: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = project.py();
    let defer_to: Bound<'py, PyAny> = native_field(options, "defer_to")?;
    if defer_to.is_none() {
        return Ok(py.None().into_bound(py));
    }
    let deferred_target: Bound<'py, PyAny> = resolve_deferred_target_config(
        &discovered,
        &defer_to,
        &native_field(project, "effective_target_name")?,
    )?;
    Ok(build_deferred_locations(
        &project,
        &deferred_target,
        &native_field(project, "effective_vars")?,
        &adapter.call_method0("default_schema")?,
        &adapter.call_method0("default_database")?,
        &native_field(adapter, "render_qualified_name")?,
    )?
    .into_any())
}

/// What one audit, check, seed or test command compiles its static context from.
pub(crate) struct StaticContextRequest<'py> {
    pub(crate) discovered: Bound<'py, PyAny>,
    pub(crate) adapter: Bound<'py, PyAny>,
    pub(crate) options: Bound<'py, PyAny>,
    pub(crate) selected_keys: Option<Bound<'py, PyAny>>,
    pub(crate) relation_keys: Option<Bound<'py, PyAny>>,
    pub(crate) on_progress: Option<Bound<'py, PyAny>>,
}

/// Run canonical compile, selector, and relation phases without build planning.
pub(crate) fn compile_static_command_context<'py>(
    request: StaticContextRequest<'py>,
) -> PyResult<Bound<'py, PyAny>> {
    let StaticContextRequest {
        discovered,
        adapter,
        options,
        selected_keys,
        relation_keys,
        on_progress,
    } = request;
    let py: Python<'py> = discovered.py();
    let none = || py.None().into_bound(py);
    let options: Bound<'py, PyAny> = unit_test_selectors_applied(&options, &discovered)?;
    let mut selected_keys: Bound<'py, PyAny> = selected_keys.unwrap_or_else(none);
    if selected_keys.is_none()
        && !native_field(&options, "sql_test_selection")?
            .getattr("models_selected")?
            .is_truthy()?
    {
        selected_keys = PyFrozenSet::empty(py)?.into_any();
    }
    let compiled: Bound<'py, PyAny> = compile_project_phase(
        (&discovered, &adapter),
        &options,
        &on_progress.unwrap_or_else(none),
    )?;
    let project: Bound<'py, PyAny> = native_field(&compiled, "project")?;
    let selective: bool = native_field(&options, "select")?.is_truthy()?
        || native_field(&options, "exclude")?.is_truthy()?;
    if selected_keys.is_none()
        && selective
        && native_field(&options, "resolve_python_run_selectors")?.is_truthy()?
    {
        let graph: Bound<'py, PyAny> = project_graph(&project)?;
        let selection: Bound<'py, PyAny> = run_selection_from_inputs(
            (
                native_field(&options, "select")?.extract()?,
                native_field(&options, "exclude")?.extract()?,
            ),
            &graph,
            &discovered,
        )?;
        selected_keys = native_field(&selection, "sql_keys")?;
    }
    let deferred: Bound<'py, PyAny> =
        deferred_locations((&discovered, &adapter), &options, &project)?;
    let scope: Bound<'py, PyAny> = resolve_static_command_scope(
        &project,
        &new_record_with(
            py,
            RecordId::PlannerSelection,
            &[
                ("select", native_field(&options, "select")?),
                ("exclude", native_field(&options, "exclude")?),
                ("selected_keys", selected_keys),
                (
                    "sql_test_selection",
                    native_field(&options, "sql_test_selection")?,
                ),
            ],
        )?,
        native_field(&options, "auto_load_sources")?.extract()?,
    )?;
    let relations: Bound<'py, PyAny> = static_relation_context(
        (project.clone(), Dialect::of(&adapter)?, scope.clone()),
        new_record_with(
            py,
            RecordId::DeferralInputs,
            &[
                ("deferred_locations", deferred),
                (
                    "defer_sources_to",
                    native_field(&options, "defer_sources_to")?,
                ),
                (
                    "source_deferral_enabled",
                    native_field(&options, "source_deferral_enabled")?,
                ),
            ],
        )?,
        (
            native_field(&discovered, "project_config")?,
            native_field(&discovered, "local_config")?,
        ),
        relation_keys.unwrap_or_else(none),
    )?;
    new_record_with(
        py,
        RecordId::StaticCommandContext,
        &[
            ("project", project),
            ("scope", scope),
            ("relations", relations),
            (
                "connection_config",
                native_field(&compiled, "connection_config")?,
            ),
            (
                "compile_seconds",
                native_field(&compiled, "compile_seconds")?,
            ),
        ],
    )
}
