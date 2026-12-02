//! Refuse a compile whose job or sensor selectors would not resolve at publish, or whose clone and janitor jobs could not run, as `OrchestrationDeclarationError` (D017).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use sqlbuild_analysis::graph::models::ProjectGraph;
use sqlbuild_discovery::orchestration_files::models::{
    FilePosition, JobWorkFile, OrchestrationInventory,
};
use sqlbuild_python_base::orchestration_reads::main::declared_at::declared_at;
use sqlbuild_python_base::orchestration_reads::main::imported_declarations::imported_declarations;
use sqlbuild_python_base::orchestration_reads::models::AuthoredSensor;
use sqlbuild_python_base::records::main::fields::field::field;
use sqlbuild_python_front::discovery::main::sources::orchestration_declarations::orchestration_declarations;
use sqlbuild_python_front::discovery::main::sources::orchestration_failure::orchestration_failure;

use crate::graph::models::ProjectSelection;
use crate::native_host::main::sensor_selection::sensor_selection;
use crate::project_snapshot::_helpers::snapshot::snapshot_declarations::declared_for;
use crate::project_snapshot::constants::EXECUTED_SUCCESSFULLY;
use crate::project_snapshot::main::python_declarations::python_declarations;

/// Every job and sensor selector declared for the project's target, resolved as publication resolves them, and every clone origin and group member checked; one error names each that fails.
pub fn orchestration_selectors(
    project_dir: &Bound<'_, PyAny>,
    (project, discovered_inputs): (&Bound<'_, PyAny>, &Bound<'_, PyAny>),
    graph: &ProjectGraph,
) -> PyResult<()> {
    let py = project_dir.py();
    let inventory: OrchestrationInventory = orchestration_declarations(project_dir)?;
    if inventory.jobs.is_empty() && inventory.sensors.is_empty() {
        return Ok(());
    }
    let target: String = field(project, "effective_target_name")?
        .extract::<Option<String>>()?
        .unwrap_or_default();
    let selected = ProjectSelection::new(project, discovered_inputs)?;
    let mut failures: Vec<String> = job_failures(&inventory, &target, (graph, &selected));
    failures.extend(work_failures(
        &inventory,
        &target,
        &configured_targets(discovered_inputs)?,
    ));
    if !inventory.sensors.is_empty() {
        let root: std::path::PathBuf = project_dir.extract()?;
        let declarations = python_declarations(py, &root, &inventory)?;
        let sensors: Vec<AuthoredSensor> = imported_declarations(py, declarations)?.sensors;
        failures.extend(sensor_failures(
            (py, &root),
            sensors,
            &target,
            (graph, &selected),
        )?);
    }
    if failures.is_empty() {
        return Ok(());
    }
    Err(orchestration_failure(py, failures.join("\n")))
}

/// `path:line:column: job NAME: error` for each job whose `select` or `exclude` does not resolve.
fn job_failures(
    inventory: &OrchestrationInventory,
    target: &str,
    (graph, selected): (&ProjectGraph, &ProjectSelection),
) -> Vec<String> {
    let tokens = |value: &str| {
        value
            .split_whitespace()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    inventory
        .jobs
        .iter()
        .filter(|(_, job)| declared_for(&job.run.targets, target))
        .filter_map(|(path, job)| {
            let select = job.select.as_ref()?;
            let exclude: &str = job.exclude.as_ref().map_or("", |exclude| &exclude.value);
            let error = selected
                .run_keys(graph, &tokens(&select.value), &tokens(exclude))
                .err()?;
            let FilePosition { line, column } = select.position;
            Some(format!(
                "{path}:{line}:{column}: job {}: {error}",
                job.run.name.value
            ))
        })
        .collect()
}

/// Every target the project and local config declare.
fn configured_targets(discovered_inputs: &Bound<'_, PyAny>) -> PyResult<BTreeSet<String>> {
    let mut names: BTreeSet<String> = BTreeSet::new();
    for config in ["project_config", "local_config"] {
        for name in field(&field(discovered_inputs, config)?, "targets")?.try_iter()? {
            names.insert(name?.extract()?);
        }
    }
    Ok(names)
}

/// `path:line:column: ...` for each clone job whose origin is unknown or its own target, and each group that lists a clone or janitor job.
fn work_failures(
    inventory: &OrchestrationInventory,
    target: &str,
    known: &BTreeSet<String>,
) -> Vec<String> {
    let mut failures: Vec<String> = Vec::new();
    let mut kinds: BTreeMap<&str, &str> = BTreeMap::new();
    for (path, job) in &inventory.jobs {
        if !declared_for(&job.run.targets, target) {
            continue;
        }
        let name: &str = &job.run.name.value;
        let JobWorkFile::Clone { from, .. } = &job.work else {
            if matches!(job.work, JobWorkFile::Janitor(_)) {
                kinds.insert(name, "janitor");
            }
            continue;
        };
        kinds.insert(name, "clone");
        let FilePosition { line, column } = from.position;
        let problem: Option<String> = if from.value == target {
            Some(format!(
                "clone.from is '{target}', the target the job runs on; a clone copies from another target"
            ))
        } else if !known.contains(&from.value) {
            Some(format!("clone.from names unknown target '{}'", from.value))
        } else {
            None
        };
        failures.extend(problem.map(|problem| format!("{path}:{line}:{column}: job {name}: {problem}")));
    }
    for (path, group) in &inventory.groups {
        if !declared_for(&group.run.targets, target) {
            continue;
        }
        for member in &group.jobs {
            if let Some(kind) = kinds.get(member.value.as_str()) {
                let FilePosition { line, column } = member.position;
                failures.push(format!(
                    "{path}:{line}:{column}: job group {}: {} is a {kind} job; only build jobs run in a group",
                    group.run.name.value, member.value
                ));
            }
        }
    }
    failures
}

/// `path:line: sensor NAME: error` for each sensor whose condition selectors do not resolve.
fn sensor_failures(
    (py, project_dir): (Python<'_>, &Path),
    sensors: Vec<AuthoredSensor>,
    target: &str,
    graph: (&ProjectGraph, &ProjectSelection),
) -> PyResult<Vec<String>> {
    let mut failures: Vec<String> = Vec::new();
    for sensor in sensors {
        let (Some(name), Some(when)) = (sensor.name, sensor.when) else {
            continue;
        };
        if !sensor.targets.is_empty() && !sensor.targets.iter().any(|value| value == target) {
            continue;
        }
        let site: String = declared_at(project_dir, sensor.declared_at)?
            .map_or_else(String::new, |at| format!("{}:{}: ", at.path, at.line));
        let mut checks: Vec<(Vec<String>, String)> = Vec::new();
        if let Some(select) = when.select {
            checks.push((
                select.split_whitespace().map(str::to_owned).collect(),
                when.kind,
            ));
        }
        if let Some(selectors) = when.executed_successfully {
            checks.push((selectors, EXECUTED_SUCCESSFULLY.to_owned()));
        }
        for (selectors, field_name) in checks {
            if let Err(error) = sensor_selection(graph, &selectors, &field_name) {
                failures.push(format!("{site}sensor {name}: {}", error.value(py)));
            }
        }
    }
    Ok(failures)
}
