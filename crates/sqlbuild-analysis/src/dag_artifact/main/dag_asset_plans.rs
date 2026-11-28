//! The asset nodes an orchestrator definition owns and their dependencies.

use std::collections::{HashMap, HashSet};

use crate::dag_artifact::_helpers::projection::{nodes_by_id, upstream_by_id};
use crate::dag_artifact::constants::LOAD_KIND;
use crate::dag_artifact::models::{AssetNodePlan, AssetProjectionPolicy, DagProjectionGraph};

/// Each node of an asset kind, in artifact order, with its upstream nodes in edge order; a load upstream is stepped past to its own upstream, or the error naming an upstream of a load the artifact lacks.
pub fn dag_asset_plans(
    graph: &DagProjectionGraph,
    policy: &AssetProjectionPolicy,
) -> Result<Vec<AssetNodePlan>, String> {
    let nodes: HashMap<&str, usize> = nodes_by_id(graph);
    let upstream: HashMap<&str, Vec<&str>> = upstream_by_id(graph);
    let mut plans: Vec<AssetNodePlan> = Vec::new();
    for (index, node) in graph.nodes.iter().enumerate() {
        if !policy.asset_kinds.contains(&node.kind) {
            continue;
        }
        plans.push(AssetNodePlan {
            node: index,
            upstream: asset_dependencies((graph, policy), (&nodes, &upstream), &node.id)?,
        });
    }
    Ok(plans)
}

/// The upstream nodes of the asset `id`, in edge order, stepping past loads to their own upstream.
fn asset_dependencies(
    (graph, policy): (&DagProjectionGraph, &AssetProjectionPolicy),
    (nodes, upstream): (&HashMap<&str, usize>, &HashMap<&str, Vec<&str>>),
    id: &str,
) -> Result<Vec<usize>, String> {
    let is_asset = |index: usize| policy.asset_kinds.contains(&graph.nodes[index].kind);
    let upstream_of = |id: &str, through: Option<usize>| -> Vec<(String, Option<usize>)> {
        let ids: &[&str] = upstream.get(id).map(Vec::as_slice).unwrap_or_default();
        ids.iter()
            .rev()
            .map(|id| ((*id).to_owned(), through))
            .collect()
    };
    let mut dependencies: Vec<usize> = Vec::new();
    let mut stepped: HashSet<usize> = HashSet::new();
    let mut pending: Vec<(String, Option<usize>)> = upstream_of(id, None);
    while let Some((upstream_id, through)) = pending.pop() {
        let Some(&dependency) = nodes.get(upstream_id.as_str()) else {
            if let Some(load) = through {
                return Err(format!(
                    "'{}' depends on '{upstream_id}', which the SQLBuild DAG artifact has \
                     no node for; regenerate the artifact with `sqb dag`",
                    graph.nodes[load].id
                ));
            }
            continue;
        };
        if graph.nodes[dependency].kind == LOAD_KIND {
            if stepped.insert(dependency) {
                pending.extend(upstream_of(&upstream_id, Some(dependency)));
            }
            continue;
        }
        if (!policy.upstream_asset_kinds_only || is_asset(dependency))
            && (through.is_none() || !dependencies.contains(&dependency))
        {
            dependencies.push(dependency);
        }
    }
    Ok(dependencies)
}
