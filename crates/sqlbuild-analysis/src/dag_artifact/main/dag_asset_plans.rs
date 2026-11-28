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
    let is_asset = |index: usize| policy.asset_kinds.contains(&graph.nodes[index].kind);
    let mut plans: Vec<AssetNodePlan> = Vec::new();
    for (index, node) in graph.nodes.iter().enumerate() {
        if !is_asset(index) {
            continue;
        }
        let mut dependencies: Vec<usize> = Vec::new();
        let mut stepped: HashSet<usize> = HashSet::new();
        let mut pending: Vec<(&str, Option<usize>)> = upstream
            .get(node.id.as_str())
            .into_iter()
            .flatten()
            .rev()
            .map(|id| (*id, None))
            .collect();
        while let Some((upstream_id, through)) = pending.pop() {
            let Some(&dependency) = nodes.get(upstream_id) else {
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
                    pending.extend(
                        upstream
                            .get(upstream_id)
                            .into_iter()
                            .flatten()
                            .rev()
                            .map(|id| (*id, Some(dependency))),
                    );
                }
                continue;
            }
            if (!policy.upstream_asset_kinds_only || is_asset(dependency))
                && (through.is_none() || !dependencies.contains(&dependency))
            {
                dependencies.push(dependency);
            }
        }
        plans.push(AssetNodePlan {
            node: index,
            upstream: dependencies,
        });
    }
    Ok(plans)
}
