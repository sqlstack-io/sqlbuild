//! What a run refused before it planned would have held back, as core's execution graph over the published nodes decides it.

use std::collections::BTreeSet;
use std::convert::Infallible;

use dagnet_engine::execution_graph::main::execution_graph::execution_graph;
use dagnet_engine::execution_graph::models::{ExecutionGraph, Outcomes};
use sqlbuild_orchestration::run_core::group_outcomes::main::held_back::held_back;
use sqlbuild_orchestration::run_core::group_outcomes::main::standing_seeds::standing_seeds;
use sqlbuild_orchestration::run_core::group_outcomes::models::{
    HeldBackKind, HeldBackNode, UpstreamNodeOutcome, UpstreamOutcome, UpstreamRoot,
};

use crate::project_snapshot::main::published_upstream::published_upstream;
use crate::project_snapshot::models::NativeOrchestrationSnapshot;

/// Each node of `selected` a run refused before it planned would have held back: by how the group's `upstream` members' nodes ended, a kept load counting as not run since no warehouse says its table stands, or by one of `failed`, which failed before anything ran.
pub(crate) fn unplanned_held_back(
    snapshot: &NativeOrchestrationSnapshot,
    (upstream, selected): (&[UpstreamOutcome], &BTreeSet<String>),
    failed: &BTreeSet<String>,
) -> Vec<HeldBackNode> {
    let graph: ExecutionGraph = published_graph(snapshot, upstream);
    let failures: Vec<UpstreamOutcome> = failed.iter().map(|key| failed_root(key)).collect();
    let unasked = |id: &str| Ok::<bool, Infallible>(!id.starts_with("source:"));
    let Ok((standing, _)) = standing_seeds(upstream, selected, unasked);
    let seeds = standing.iter().chain(&failures);
    let own = selected.iter().filter(|key| !failed.contains(*key));
    let outcomes: Outcomes = Outcomes::for_graph(&graph);
    held_back(&graph, outcomes, seeds, own.map(String::as_str)).1
}

/// The graph over the snapshot's published nodes and their deps, with the upstream members' nodes it names.
fn published_graph(
    snapshot: &NativeOrchestrationSnapshot,
    upstream: &[UpstreamOutcome],
) -> ExecutionGraph {
    let published = published_upstream(&snapshot.input.nodes);
    let mut edges: Vec<(String, String)> = Vec::new();
    for (key, deps) in &published {
        edges.extend(deps.iter().map(|dep| (dep.clone(), key.clone())));
    }
    let seeded = upstream.iter().flat_map(UpstreamOutcome::keys);
    execution_graph(
        published.into_keys().chain(seeded),
        edges,
        (Vec::<(String, String)>::new(), Vec::new()),
        Vec::new(),
    )
}

/// The node `key`, failed before anything ran, as the root of what it holds back.
fn failed_root(key: &str) -> UpstreamOutcome {
    UpstreamOutcome {
        node_key: key.to_owned(),
        outcome: UpstreamNodeOutcome::Failed,
        root: Some(UpstreamRoot {
            node_key: key.to_owned(),
            job_key: None,
            kind: HeldBackKind::Failure,
        }),
    }
}
