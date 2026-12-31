//! Find job group members that wait on each other or exclude waits the lineage doesn't allow, from the same waits publication derives, or that build the same node.

use std::collections::{BTreeMap, BTreeSet};

use dagnet_discovery::graph::models::DependencyNode;
use dagnet_project::orchestration_files::models::FilePosition;
use dagnet_store::store::errors::ControlError;
use sqlbuild_analysis::graph::models::ProjectGraph;
use sqlbuild_analysis::python_selection::main::group_member_overlaps::group_member_overlaps;
use sqlbuild_discovery::orchestration_files::models::OrchestrationInventory;
use sqlbuild_orchestration::declarations::main::groups::group_waits::group_waits;

use crate::graph::models::ProjectSelection;
use crate::project_snapshot::_helpers::snapshot::snapshot_declarations::{
    declared_for, job_builds_functions, member_exclusions, without_unbuilt_functions,
};
use crate::project_snapshot::_helpers::snapshot::snapshot_project::dependency_key;

/// Whether any group declared for `target` lists two or more jobs, so its members could wait on each other.
pub(crate) fn has_groups(inventory: &OrchestrationInventory, target: &str) -> bool {
    inventory
        .groups
        .iter()
        .any(|(_, group)| group.jobs.len() > 1 && declared_for(&group.run.targets, target))
}

/// Each node key and the keys it reads, as publication records them in node `deps`.
fn node_deps(
    graph: &ProjectGraph,
    selected: &ProjectSelection,
) -> BTreeMap<String, BTreeSet<String>> {
    let compiled = graph
        .upstream
        .iter()
        .map(|((kind, name), upstream)| DependencyNode {
            kind,
            name,
            deps: upstream.iter().map(dependency_key).collect(),
        });
    let mut deps = DependencyNode::merged(compiled.chain(selected.node_deps()));
    for node in &selected.nodes.nodes {
        if let Some(source) = selected.intermediate_source(&node.kind, &node.name) {
            deps.entry(source)
                .or_default()
                .insert(format!("{}:{}", node.kind, node.name));
        }
    }
    deps
}

/// One `path:line:column: message` per group declared for `target` whose members build the same node, wait on each other or exclude a wait the lineage doesn't allow; jobs whose selector fails are left out, and a job that doesn't build functions waits on the member that does, as publication derives it from `builds_functions`.
pub(crate) fn group_member_failures(
    inventory: &OrchestrationInventory,
    (target, builds_functions): (&str, bool),
    (graph, selected): (&ProjectGraph, &ProjectSelection),
    inherited: &BTreeMap<(String, String), String>,
) -> Vec<String> {
    let tokens = |value: &str| {
        value
            .split_whitespace()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let mut terms: BTreeMap<&str, (Vec<String>, Vec<String>)> = BTreeMap::new();
    let mut builds: BTreeMap<&str, bool> = BTreeMap::new();
    for (_, job) in &inventory.jobs {
        if !declared_for(&job.run.targets, target) {
            continue;
        }
        let Some(select) = &job.select else {
            continue;
        };
        let exclude: &str = job.exclude.as_ref().map_or("", |exclude| &exclude.value);
        terms.insert(
            &job.run.name.value,
            (tokens(&select.value), tokens(exclude)),
        );
        builds.insert(
            &job.run.name.value,
            job_builds_functions(&job.settings, builds_functions),
        );
    }
    let mut jobs: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    for (name, (select, exclude)) in &terms {
        if let Ok(selection) = selected.run_keys(graph, select, exclude) {
            jobs.insert(name, without_unbuilt_functions(selection, builds[name]));
        }
    }
    let deps: BTreeMap<String, BTreeSet<String>> = node_deps(graph, selected);
    let mut failures: Vec<String> = Vec::new();
    for (path, group) in &inventory.groups {
        if !declared_for(&group.run.targets, target) {
            continue;
        }
        let selections: BTreeMap<String, BTreeSet<String>> = group
            .jobs
            .iter()
            .filter_map(|member| {
                let selection = jobs.get(member.value.as_str())?;
                Some((member.value.clone(), selection.clone()))
            })
            .collect();
        let members: Vec<(String, Vec<String>, Vec<String>)> = selections
            .keys()
            .filter_map(|member| {
                let (select, exclude) = terms.get(member.as_str())?;
                Some((member.clone(), select.clone(), exclude.clone()))
            })
            .collect();
        let name: &str = &group.run.name.value;
        let member_names: BTreeSet<String> = selections.keys().cloned().collect();
        let exclusions = member_exclusions(&group.dependencies, &member_names);
        let messages = [
            group_member_overlaps(
                (selected.sql(graph), &selected.nodes),
                name,
                &members,
                inherited,
            ),
            match group_waits(&selections, &deps, (name, &exclusions)) {
                Ok(_) => None,
                Err(ControlError::Invalid(message)) => Some(message),
                Err(error) => Some(error.to_string()),
            },
        ];
        let FilePosition { line, column } = group.run.name.position;
        for message in messages.into_iter().flatten() {
            failures.push(format!("{path}:{line}:{column}: {message}"));
        }
    }
    failures
}
