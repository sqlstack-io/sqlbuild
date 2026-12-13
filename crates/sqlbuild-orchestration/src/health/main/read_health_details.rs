//! Health details for a person who may manage people, as the server settings are.

use uuid::Uuid;

use crate::authorization::main::decisions::begin_authorized::begin_authorized;
use crate::credentials::models::{Action, AuditContext, DefaultRole, PermissionScope};
use crate::health::_helpers::details::health_details;
use crate::health::_helpers::writer_summary::writer_summary;
use crate::health::models::{HealthDetails, ServerHealth};
use crate::store::errors::ControlError;
use crate::store::main::commit::commit;
use crate::store::models::ControlStore;
use crate::store::models::TransactionMode;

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
