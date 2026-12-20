//! `core_plan`: Stage 1 over a host's upstream rows, the order its nodes run in and each node's readers.

use std::hash::Hash;

use dagnet_discovery::graph::main::downstream_edges::downstream_edges;

use crate::plan::models::CorePlan;
use dagnet_discovery::graph::main::dependency_order::dependency_order;

/// The core plan of `upstream`, or the keys a cycle leaves unordered, ascending.
pub fn core_plan<K: Clone + Eq + Hash + Ord>(
    upstream: &[(K, Vec<K>)],
) -> Result<CorePlan<K>, Vec<K>> {
    Ok(CorePlan {
        order: dependency_order(upstream)?,
        downstream: downstream_edges(upstream),
    })
}
