//! A change stream subscribes before the target's view loads, so no state change after its first refetch is missed, and holds the target watched while it is open.

use dagnet_server::api::models::NodeStatusUpdate;
use tokio::sync::broadcast;
use uuid::Uuid;

use crate::node_states::_helpers::views::{current_view, watch_target};
use crate::node_states::models::{NodeStateCache, NodeStatesWatch};
use dagnet_store::store::errors::ControlError;

pub(crate) async fn watch_node_states(
    cache: &NodeStateCache,
    scope: (Uuid, &str),
) -> Result<(broadcast::Receiver<NodeStatusUpdate>, NodeStatesWatch), ControlError> {
    let updates = cache.updates.subscribe();
    let watch = watch_target(cache, scope);
    current_view(cache, scope, None).await?;
    Ok((updates, watch))
}
