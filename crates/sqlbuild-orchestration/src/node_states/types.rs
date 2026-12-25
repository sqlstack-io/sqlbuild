//! The node state views this server keeps.

/// This server's node state views, keyed by location and target; clones share them.
pub type NodeStateCache =
    dagnet_server::node_states::models::NodeStateCache<crate::runs::models::SqlRunHost>;
