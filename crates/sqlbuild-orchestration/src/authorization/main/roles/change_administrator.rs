//! Live administrator checks, final-admin protection and audit share one lock.

use uuid::Uuid;

use crate::authorization::models::{Action, DefaultRole};
use crate::authorization::types::PermissionScope;
use dagnet_auth::access::main::administrators::apply_change::apply_change;
use dagnet_auth::access::main::decisions::begin_authorized::begin_authorized;
use dagnet_auth::access::models::AdministratorChange;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use dagnet_store::store::models::TransactionMode;

pub async fn change_administrator(
    store: &ControlStore,
    (context, actor): (&AuditContext, Uuid),
    (principal_id, change): (Uuid, AdministratorChange),
) -> Result<bool, ControlError> {
    let (transaction, context) = begin_authorized(
        (store, TransactionMode::Write),
        (context, actor),
        &PermissionScope::action(
            match change {
                AdministratorChange::Grant | AdministratorChange::Revoke => Action::RoleAssign,
                AdministratorChange::Disable | AdministratorChange::Enable => Action::UserManage,
            },
            None,
        ),
        DefaultRole::None,
    )
    .await?;
    apply_change(transaction, &context, (principal_id, change)).await
}
