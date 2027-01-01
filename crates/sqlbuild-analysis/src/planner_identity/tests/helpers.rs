use std::collections::HashSet;

use crate::planner_identity::models::StalenessGraph;
use dagnet_planner::planner_identity::models::GraphKey;

pub(super) fn key(kind: &str, name: &str) -> GraphKey {
    GraphKey {
        kind: kind.to_owned(),
        name: name.to_owned(),
    }
}

pub(super) fn model(name: &str) -> GraphKey {
    key("model", name)
}

pub(super) fn names(values: &[&str]) -> HashSet<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

pub(super) fn texts(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

pub(super) fn staleness_graph(
    edges: &[(GraphKey, &[GraphKey])],
    selected: &[&str],
) -> StalenessGraph {
    StalenessGraph {
        upstream_deps: edges
            .iter()
            .map(|(node, upstream)| (node.clone(), upstream.to_vec()))
            .collect(),
        selected_model_names: texts(selected),
        ..StalenessGraph::default()
    }
}

/// The staleness graph of a model chain whose most upstream model changed outside the run set.
pub(super) fn chain_staleness_graph(depth: usize) -> StalenessGraph {
    let head: String = format!("m{}", depth - 1);
    let mut graph = StalenessGraph {
        upstream_deps: (1..depth)
            .map(|index| {
                (
                    model(&format!("m{index}")),
                    vec![model(&format!("m{}", index - 1))],
                )
            })
            .collect(),
        selected_model_names: vec![head.clone()],
        ..StalenessGraph::default()
    };
    graph.changed.models = names(&["m0"]);
    graph.run.models = HashSet::from([head]);
    graph
}
