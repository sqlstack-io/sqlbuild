//! `sqb lineage job_group:`: compile the project's job groups offline and print what each member waits for.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use serde_json::json;
use sqlbuild_analysis::lineage_command::constants::JSON_OUTPUT_FORMAT;
use sqlbuild_analysis::lineage_command::errors::LineageError;
use sqlbuild_analysis::lineage_command::models::GroupLineageTarget;
use sqlbuild_core::cli_text::models::CliStyle;
use sqlbuild_discovery::orchestration_files::models::OrchestrationInventory;
use sqlbuild_orchestration::declarations::main::groups::group_lineage::group_lineage;
use sqlbuild_orchestration::declarations::main::groups::render_group_lineage::render_group_lineage;
use sqlbuild_python_base::records::main::construct::new_record_with::new_record_with;
use sqlbuild_python_base::records::main::fields::field::field;
use sqlbuild_python_base::records::types::RecordId;
use sqlbuild_python_compile::compile_driver::main::setup::compiled_phase::compiled_phase;
use sqlbuild_python_front::discovery::main::sources::orchestration_declarations::orchestration_declarations;
use sqlbuild_python_project::compiled_views::models::NativeProjectView;

use crate::bindings::_helpers::lineage::lineage_command::user_error;
use crate::bindings::_helpers::location_command::snapshot::orchestration_snapshot;
use crate::bindings::_helpers::query_command::project::{ProjectInputs, project_adapter};

/// The group's lineage text or JSON; `None` for a `job:` target that names no group, an error when it does.
pub(super) fn group_lineage_output(
    py: Python<'_>,
    request: &Bound<'_, PyAny>,
    (project_dir, target): (&Bound<'_, PyAny>, GroupLineageTarget),
    style: CliStyle,
) -> PyResult<Option<String>> {
    let (group, member) = match target {
        GroupLineageTarget::Group { group, member } => (group, member),
        GroupLineageTarget::Job(job) => {
            let inventory = orchestration_declarations(project_dir)?;
            if !inventory
                .groups
                .iter()
                .any(|(_, group)| group.run.name.value == job)
            {
                return Ok(None);
            }
            let help = format!("use job_group:{job}, or job:<member> --within job_group:{job}");
            let message = format!("job:{job} names a job group, not a job");
            return Err(user_error(
                py,
                LineageError::new("C314", &message).with_help(&help),
            ));
        }
    };
    let project = project_adapter(
        py,
        Some(project_dir.clone()),
        ProjectInputs::DiscoveredDeferringSecrets,
    )?;
    let vars: Bound<'_, PyAny> = field(request, "cli_vars")?;
    let mut options: Vec<(&str, Bound<'_, PyAny>)> =
        vec![("no_sql_validation", field(request, "no_sql_validation")?)];
    if !vars.is_none() {
        options.push(("cli_vars", vars));
    }
    let options = new_record_with(py, RecordId::CompilePipelineOptions, &options)?;
    let compiled = compiled_phase(
        (&project.discovered, &project.adapter),
        &options,
        &py.None().into_bound(py),
        None,
    )?;
    let compiled_project = field(&compiled, "project")?;
    let view = compiled_project.cast::<NativeProjectView>()?.borrow();
    let target: String = view.effective_target_name().unwrap_or_default();
    let metadata = json!({
        "location_id": "00000000-0000-0000-0000-000000000000",
        "target": target,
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
    let snapshot = orchestration_snapshot(
        view,
        &metadata.to_string(),
        project_dir.extract()?,
        (project.discovered.clone(), true),
    )?;
    let lineage = match group_lineage(&snapshot.input, &group, member.as_deref()) {
        Ok(lineage) => lineage,
        Err(message) => {
            let inventory = orchestration_declarations(project_dir)?;
            let message: String =
                not_on_target(&inventory, (&group, member.as_deref()), &target).unwrap_or(message);
            return Err(user_error(py, LineageError::new("C315", &message)));
        }
    };
    let output_format: String = field(request, "output_format")?.extract()?;
    Ok(Some(render_group_lineage(
        &lineage,
        output_format == JSON_OUTPUT_FORMAT,
        style,
    )))
}

/// Why `group` or its `member` is missing when the project declares it for other targets than `target` only.
fn not_on_target(
    inventory: &OrchestrationInventory,
    (group, member): (&str, Option<&str>),
    target: &str,
) -> Option<String> {
    let elsewhere = |kind: &str, name: &str, targets: &[String]| {
        (!targets.is_empty() && !targets.iter().any(|declared| declared == target)).then(|| {
            format!(
                "{kind} {name} is not declared for target {target}; it is declared for {}",
                targets.join(", ")
            )
        })
    };
    let (_, declared) = inventory
        .groups
        .iter()
        .find(|(_, declared)| declared.run.name.value == group)?;
    if let Some(message) = elsewhere("job group", group, &declared.run.targets) {
        return Some(message);
    }
    let member = member?;
    let (_, job) = inventory
        .jobs
        .iter()
        .find(|(_, job)| job.run.name.value == member)?;
    declared
        .jobs
        .iter()
        .any(|name| name.value == member)
        .then(|| elsewhere("job", member, &job.run.targets))
        .flatten()
}
