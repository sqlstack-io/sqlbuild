//! Jobs that select functions by name but would not build them, because `build_functions` resolves to false.

use dagnet_project::orchestration_files::models::FilePosition;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::types::PyString;
use sqlbuild_analysis::graph::models::ProjectGraph;
use sqlbuild_analysis::job_settings::main::job_named_functions::job_named_functions;
use sqlbuild_discovery::orchestration_files::models::OrchestrationInventory;
use sqlbuild_python_front::command_runtime::main::configured_build_functions::configured_build_functions;

use crate::job_settings::constants::BUILD_FUNCTIONS_SETTING;
use crate::project_snapshot::_helpers::snapshot::snapshot_declarations::declared_for;

/// `path:line:column: job NAME: ...` for each job declared for `target` whose `select` names functions while `build_functions` is false for it.
pub(crate) fn job_function_failures(
    inventory: &OrchestrationInventory,
    target: &str,
    (graph, discovered_inputs): (&ProjectGraph, &Bound<'_, PyAny>),
) -> PyResult<Vec<String>> {
    let tokens = |value: &str| {
        value
            .split_whitespace()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let py = discovered_inputs.py();
    let selected_target = if target.is_empty() {
        py.None().into_bound(py)
    } else {
        PyString::new(py, target).into_any()
    };
    let configured: Option<(String, bool)> =
        configured_build_functions(discovered_inputs, &selected_target)?.extract()?;
    let mut failures: Vec<String> = Vec::new();
    for (path, job) in &inventory.jobs {
        let Some(select) = job.select.as_ref() else {
            continue;
        };
        if !declared_for(&job.run.targets, target) {
            continue;
        }
        let (source, position): (String, FilePosition) =
            match job.settings.get(BUILD_FUNCTIONS_SETTING) {
                Some(value) if value.as_bool() == Some(false) => (
                    "the job's [settings]".to_owned(),
                    job.setting_positions
                        .get(BUILD_FUNCTIONS_SETTING)
                        .copied()
                        .unwrap_or(select.position),
                ),
                Some(_) => continue,
                None => match &configured {
                    Some((source, false)) => (source.clone(), select.position),
                    _ => continue,
                },
            };
        let exclude: &str = job.exclude.as_ref().map_or("", |exclude| &exclude.value);
        let named: Vec<String> =
            job_named_functions(graph, &tokens(&select.value), &tokens(exclude))
                .into_iter()
                .map(|(_, name)| name)
                .collect();
        if named.is_empty() {
            continue;
        }
        let FilePosition { line, column } = position;
        failures.push(format!(
            "{path}:{line}:{column}: job {}: selects functions {} but build_functions is false ({source}), so it would not build them; set build_functions = true in the job's [settings], or select them in the job that builds functions",
            job.run.name.value,
            named.join(", ")
        ));
    }
    Ok(failures)
}
