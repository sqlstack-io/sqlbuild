//! `held_back`: what a member's build holds back because of how its upstream members' nodes ended.

use std::collections::BTreeMap;

use sqlbuild_core::execution_graph::main::held_by::held_by;
use sqlbuild_core::execution_graph::main::seed_outcomes::seed_outcomes;
use sqlbuild_core::execution_graph::models::{ExecutionGraph, Outcome, Outcomes};

use crate::group_outcomes::models::{HeldBackNode, UpstreamOutcome, UpstreamRoot};

/// Seed `outcomes` with how the `upstream` nodes, which the build does not run, ended, then name each of `own` that a seeded root holds back, with the root's member and the chain from it, as one build of both would.
pub fn held_back<'a, 'b>(
    graph: &ExecutionGraph,
    outcomes: Outcomes,
    upstream: impl IntoIterator<Item = &'b UpstreamOutcome>,
    own: impl IntoIterator<Item = &'a str>,
) -> (Outcomes, Vec<HeldBackNode>) {
    let seeds: Vec<&UpstreamOutcome> = upstream.into_iter().collect();
    let roots: BTreeMap<&str, &UpstreamRoot> = seeds
        .iter()
        .filter(|seed| matches!(seed.seed().1, Outcome::Failed | Outcome::NotRun))
        .filter_map(|seed| seed.root.as_ref())
        .map(|root| (root.node_key.as_str(), root))
        .collect();
    let outcomes = seed_outcomes(graph, outcomes, seeds.iter().map(|seed| seed.seed()));
    let held: Vec<HeldBackNode> = held_by(graph, &outcomes, own, |root| roots.contains_key(root))
        .into_iter()
        .map(|(node_key, root, chain)| HeldBackNode {
            node_key,
            root_job: roots[root.as_str()].job_key.clone(),
            kind: roots[root.as_str()].kind,
            root,
            chain,
        })
        .collect();
    (outcomes, held)
}
