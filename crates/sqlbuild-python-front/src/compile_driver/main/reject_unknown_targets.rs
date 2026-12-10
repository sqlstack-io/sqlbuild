//! Refuse a job, job group or Python node whose `targets` names a target the project does not configure, whatever target the build selects.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use sqlbuild_discovery::orchestration_files::models::{
    FilePosition, OrchestrationInventory, RunFile,
};
use sqlbuild_python_base::records::main::construct::new_error::new_error;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::ErrorId;

use crate::contracts::main::configured_target_names::configured_target_names;
use crate::contracts::main::unknown_target::unknown_target;
use crate::discovery::main::sources::orchestration_failure::orchestration_failure;

/// The discovered-input field holding each kind of Python node that may declare `targets`, and the decorator naming it.
const NODE_FIELDS: [(&str, &str); 5] = [
    ("loader_functions", "loader"),
    ("asset_functions", "asset"),
    ("for_each_assets", "asset"),
    ("check_functions", "check"),
    ("discover_functions", "discover"),
];

/// D017 naming each job and job group in `inventory`, at its name, whose `targets` names an unknown target; else D011 naming each such Python node in `inputs`, by file and name.
pub fn reject_unknown_targets(
    inputs: &Bound<'_, PyAny>,
    inventory: Option<&OrchestrationInventory>,
) -> PyResult<()> {
    let py: Python<'_> = inputs.py();
    let known = configured_target_names(
        &native_field(inputs, "project_config")?,
        &native_field(inputs, "local_config")?,
    )?;
    if let Some(inventory) = inventory {
        let runs = (inventory
            .jobs
            .iter()
            .map(|(path, job)| (path, "job", &job.run)))
        .chain(
            inventory
                .groups
                .iter()
                .map(|(path, group)| (path, "job group", &group.run)),
        );
        let failures: Vec<String> = runs
            .filter_map(|(path, kind, run): (&String, &str, &RunFile)| {
                let problem: String = unknown_target(&run.targets, &known)?;
                let FilePosition { line, column } = run.name.position;
                Some(format!(
                    "{path}:{line}:{column}: {kind} {}: {problem}",
                    run.name.value
                ))
            })
            .collect();
        if !failures.is_empty() {
            return Err(orchestration_failure(py, failures.join("\n")));
        }
    }
    let mut failures: Vec<String> = Vec::new();
    for (field, kind) in NODE_FIELDS {
        for node in native_field(inputs, field)?.try_iter()? {
            let node: Bound<'_, PyAny> = node?;
            let targets: Vec<String> = native_field(&node, "targets")?.extract()?;
            if let Some(problem) = unknown_target(&targets, &known) {
                failures.push(format!(
                    "{}: {kind} {}: {problem}",
                    native_field(&node, "relative_path")?,
                    native_field(&node, "name")?
                ));
            }
        }
    }
    if failures.is_empty() {
        return Ok(());
    }
    Err(new_error(
        py,
        ErrorId::PythonNodeDiscovery,
        &failures.join("\n"),
        (None, None),
    ))
}
