//! `sqb lineage job_group:`: compile the project's job groups offline and print what each member waits for.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use serde_json::json;
use sqlbuild_analysis::lineage_command::constants::JSON_OUTPUT_FORMAT;
use sqlbuild_analysis::lineage_command::errors::LineageError;
use sqlbuild_analysis::lineage_command::models::GroupLineageTarget;
use sqlbuild_core::cli_text::models::CliStyle;
use sqlbuild_orchestration::declarations::main::groups::group_lineage::group_lineage;
use sqlbuild_orchestration::declarations::main::groups::render_group_lineage::render_group_lineage;
use sqlbuild_python_base::records::main::fields::field::field;
use sqlbuild_python_compile::compile_driver::main::setup::target_compiled_phase::target_compiled_phase;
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
                LineageError::new("C309", &message).with_help(&help),
            ));
        }
    };
    let project = project_adapter(
        py,
        Some(project_dir.clone()),
        ProjectInputs::DiscoveredDeferringSecrets,
    )?;
    let vars: Bound<'_, PyAny> = field(request, "cli_vars")?;
    let compiled = target_compiled_phase(
        (&project.discovered, &project.adapter),
        &py.None().into_bound(py),
        (!vars.is_none()).then_some(&vars),
    )?;
    let compiled_project = field(&compiled, "project")?;
    let view = compiled_project.cast::<NativeProjectView>()?.borrow();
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
    let snapshot = orchestration_snapshot(
        view,
        &metadata.to_string(),
        project_dir.extract()?,
        (project.discovered.clone(), true),
    )?;
    let lineage = group_lineage(&snapshot.input, &group, member.as_deref())
        .map_err(|message| user_error(py, LineageError::new("C310", &message)))?;
    let output_format: String = field(request, "output_format")?.extract()?;
    Ok(Some(render_group_lineage(
        &lineage,
        output_format == JSON_OUTPUT_FORMAT,
        style,
    )))
}
