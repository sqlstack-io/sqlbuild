//! A person lists the current nodes with view on all of them, without their states, served from the held view and tagged with its snapshot.

use uuid::Uuid;

use crate::node_states::_helpers::authorized::authorized_view;
use crate::node_states::_helpers::bodies::nodes_json;
use crate::node_states::models::NodeStateCache;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::CachedJson;
use dagnet_server::api::models::DefaultRole;
use dagnet_store::store::errors::ControlError;

pub async fn list_person_catalog_nodes(
    cache: &NodeStateCache,
    credentials: (&AuditContext, Uuid),
    scope: (Uuid, &str),
    default_role: DefaultRole,
) -> Result<CachedJson, ControlError> {
    nodes_json(&authorized_view(cache, credentials, scope, default_role).await?).await
}
