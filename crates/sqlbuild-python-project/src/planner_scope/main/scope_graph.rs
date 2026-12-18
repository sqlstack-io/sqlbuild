//! `scope_graph`: a planner scope's downstream edges as the graph Dagnet's planner walks.

use std::collections::HashMap;

use dagnet_planner::plan::models::Graph;
use sqlbuild_analysis::assembly::project::types::ObjectKey;

use crate::planner_scope::models::{ScopeData, ScopeGraph};

/// The graph of `scope`'s downstream edges, its keys numbered in first-seen order: each edge's upstream key, then its readers.
#[must_use]
pub fn scope_graph(scope: &ScopeData) -> ScopeGraph {
    let mut keys: Vec<ObjectKey> = Vec::new();
    let mut index: HashMap<ObjectKey, usize> = HashMap::new();
    for key in scope
        .downstream
        .iter()
        .flat_map(|(key, readers)| std::iter::once(key).chain(readers))
    {
        if !index.contains_key(key) {
            index.insert(key.clone(), keys.len());
            keys.push(key.clone());
        }
    }
    let mut upstream: Vec<Vec<usize>> = vec![Vec::new(); keys.len()];
    for (key, readers) in &scope.downstream {
        for reader in readers {
            upstream[index[reader]].push(index[key]);
        }
    }
    ScopeGraph {
        graph: Graph::from_upstream(upstream),
        keys,
        index,
    }
}
