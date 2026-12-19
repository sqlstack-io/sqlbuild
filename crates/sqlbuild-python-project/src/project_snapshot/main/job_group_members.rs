//! Refuse a compile whose job groups have members that build the same node, wait on each other or exclude a wait publication refuses, as `OrchestrationDeclarationError` (D017).

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_analysis::graph::models::ProjectGraph;
use sqlbuild_python_base::records::main::fields::field::field;
use sqlbuild_python_front::command_runtime::main::configured_build_functions::configured_build_functions;
use sqlbuild_python_front::discovery::main::sources::orchestration_declarations::orchestration_declarations;
use sqlbuild_python_front::discovery::main::sources::orchestration_failure::orchestration_failure;

use crate::graph::models::ProjectSelection;
use crate::project_snapshot::_helpers::snapshot::snapshot_group_members::{
    group_member_failures, has_groups,
};
use crate::project_snapshot::_helpers::snapshot::snapshot_inherited_tags::inherited_tags;

/// Every shared node, every cycle and every refused `wait_for` exclusion in every job group declared for the project's target, in one error; reads Python nodes only when a group has two or more jobs.
pub fn job_group_members(
    project_dir: &Bound<'_, PyAny>,
    (project, discovered_inputs): (&Bound<'_, PyAny>, &Bound<'_, PyAny>),
    graph: &ProjectGraph,
) -> PyResult<()> {
    let py = project_dir.py();
    let inventory = orchestration_declarations(project_dir)?;
    let effective_target = field(project, "effective_target_name")?;
    let target: String = effective_target
        .extract::<Option<String>>()?
        .unwrap_or_default();
    if !has_groups(&inventory, &target) {
        return Ok(());
    }
    let builds_functions: bool = configured_build_functions(discovered_inputs, &effective_target)?
        .extract::<Option<(String, bool)>>()?
        .is_none_or(|(_, builds)| builds);
    let selected = ProjectSelection::new(project, discovered_inputs)?;
    let failures: Vec<String> = group_member_failures(
        &inventory,
        (&target, builds_functions),
        (graph, &selected),
        &inherited_tags(project, discovered_inputs)?,
    );
    if failures.is_empty() {
        return Ok(());
    }
    Err(orchestration_failure(py, failures.join("\n")))
}
