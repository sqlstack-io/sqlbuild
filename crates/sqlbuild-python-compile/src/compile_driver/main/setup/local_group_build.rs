//! A build naming one job group, run locally as its server run runs it: the project compiled once to split the group, then each member built in turn.

use std::collections::BTreeSet;
use std::path::PathBuf;

use dagnet_selector_syntax::selector::constants::JOB_GROUP_KIND;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use serde_json::json;
use sqlbuild_python_base::command_runtime::main::resolve_cli_adapter::resolve_cli_adapter;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_front::contracts::main::resolve_effective_adapter_name::resolve_effective_adapter_name;
use sqlbuild_python_front::discovery::main::sources::orchestration_declarations::orchestration_declarations;
use sqlbuild_python_front::discovery::models::SecretPolicy;
use sqlbuild_python_project::compiled_views::models::NativeProjectView;
use sqlbuild_python_project::project_snapshot::main::planning_input::planning_input;
use sqlbuild_python_project::project_snapshot::main::run_local_group::run_local_group;
use sqlbuild_python_project::project_snapshot::models::LocalMemberBuild;

use crate::compile_driver::main::setup::target_compiled_phase::target_compiled_phase;
use crate::compile_driver::main::stages::discover_project_inputs::discover_project_inputs;
use crate::compile_driver::models::DiscoveryRequest;

/// Build the one job group `select` names in `project_dir`, alone or narrowed, member by member with `run_member`, for `target` (`None` for the project's default); `None` when the selection names no single declared group, so the build runs as one build. Only the orchestration files are read until a group is named.
pub fn local_group_build<'py>(
    py: Python<'py>,
    (project_dir, target): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    command: (&[String], (&[String], &[String])),
    run_member: &dyn Fn(Vec<String>, LocalMemberBuild) -> PyResult<i32>,
) -> PyResult<Option<i32>> {
    let (_, (select, _)) = command;
    if !names_group(project_dir, select)? {
        return Ok(None);
    }
    build_members(py, (project_dir, target), command, run_member)
}

/// Whether `select`, one token, names a job group the project declares, by `job_group:` or by its name.
fn names_group(project_dir: &Bound<'_, PyAny>, select: &[String]) -> PyResult<bool> {
    let [token] = select else {
        return Ok(false);
    };
    let groups: BTreeSet<String> = orchestration_declarations(project_dir)?
        .groups
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    let prefix: String = format!("{JOB_GROUP_KIND}:");
    Ok(!groups.is_empty()
        && token.split(',').any(|part| {
            let part = part.trim_matches('+');
            part.starts_with(&prefix) || groups.contains(part)
        }))
}

/// Build the group `command` selects over the planning snapshot of `project_dir` compiled for `target`, its orchestration declared and no project Python imported.
fn build_members<'py>(
    py: Python<'py>,
    (project_dir, target): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    command: (&[String], (&[String], &[String])),
    run_member: &dyn Fn(Vec<String>, LocalMemberBuild) -> PyResult<i32>,
) -> PyResult<Option<i32>> {
    let request: DiscoveryRequest = DiscoveryRequest {
        secret_policy: SecretPolicy::Defer,
        ..DiscoveryRequest::of(project_dir)?
    };
    let discovered: Bound<'py, PyAny> = discover_project_inputs(py, &request)?;
    let adapter: Bound<'py, PyAny> = resolve_cli_adapter(
        &resolve_effective_adapter_name(
            &native_field(&discovered, "project_config")?,
            &native_field(&discovered, "local_config")?,
        )?,
        project_dir,
    )?;
    let compiled = target_compiled_phase((&discovered, &adapter), target, None)?;
    let project = native_field(&compiled, "project")?;
    let view = project.cast::<NativeProjectView>()?.borrow();
    let metadata = json!({
        "location_id": "00000000-0000-0000-0000-000000000000",
        "target": view.effective_target_name().unwrap_or_default(),
        "generation": 1,
        "git_revision": null,
        "git_dirty": false,
        "git_author": null,
        "image_id": null,
        "environment_hash": "",
        "sqb_version": "",
        "nodes": {},
        "documents": {},
    });
    let directory: PathBuf = project_dir.extract()?;
    let (input, _, _) = planning_input(
        &view,
        &metadata.to_string(),
        &directory,
        (&discovered, (true, false)),
    )?;
    drop(view);
    run_local_group(py, command, &input, run_member)
}
