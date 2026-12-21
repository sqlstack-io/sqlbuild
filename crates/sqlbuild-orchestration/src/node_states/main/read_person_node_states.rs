//! A person reads every current node's state and its version, with the same authorization as the node list.

use uuid::Uuid;

use crate::node_states::_helpers::authorized::authorized_view;
use crate::node_states::_helpers::bodies::states_json;
use crate::node_states::models::NodeStateCache;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::CachedJson;
use dagnet_server::api::models::DefaultRole;
use dagnet_store::store::errors::ControlError;

pub async fn read_person_node_states(
    cache: &NodeStateCache,
    credentials: (&AuditContext, Uuid),
    scope: (Uuid, &str),
    default_role: DefaultRole,
) -> Result<CachedJson, ControlError> {
    states_json(&authorized_view(cache, credentials, scope, default_role).await?).await
}
