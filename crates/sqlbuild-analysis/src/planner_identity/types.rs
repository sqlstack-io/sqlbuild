//! Planner identity type aliases.

use std::collections::HashMap;

use crate::planner_identity::models::GraphKey;

/// Identity hashes in first-recorded order.
pub type IdentityHashes = Vec<(GraphKey, Option<String>)>;

/// Upstream edges and the origins of injected edges.
pub type CycleEdges<'a> = (
    &'a [(GraphKey, Vec<GraphKey>)],
    &'a HashMap<(GraphKey, GraphKey), String>,
);
