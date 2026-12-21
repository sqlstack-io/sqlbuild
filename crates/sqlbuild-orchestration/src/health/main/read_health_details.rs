//! Health details for a person who may manage people, as the server settings are.

use uuid::Uuid;

use crate::authorization::models::Action;
use crate::authorization::types::PermissionScope;
use crate::health::_helpers::details::health_details;
use crate::health::models::{HealthDetails, ServerHealth};
use dagnet_auth::access::main::decisions::begin_authorized::begin_authorized;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::DefaultRole;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::ControlStore;
use dagnet_store::store::models::TransactionMode;
use dagnet_store::writer_summary::main::writer_summary::writer_summary;

/// `health`'s details, with the operation holding this server's writer turn past a progress ping interval and this server's writer summary for the last minute, once the person is authorized to manage people.
pub async fn read_health_details(
    (store, health): (&ControlStore, &ServerHealth),
    credentials: (&AuditContext, Uuid),
) -> Result<HealthDetails, ControlError> {
    let (transaction, _) = begin_authorized(
        (store, TransactionMode::Read),
        credentials,
        &PermissionScope::action(Action::UserManage, None),
        DefaultRole::None,
    )
    .await?;
    commit(transaction).await?;
    let summary = store
        .writer_activity()?
        .and_then(|activity| writer_summary(&activity));
    Ok(health_details(health, (store.writer_holder()?, summary)))
}
