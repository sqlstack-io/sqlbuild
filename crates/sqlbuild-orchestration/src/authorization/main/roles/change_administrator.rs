//! Live administrator checks, final-admin protection and audit share one lock.

use dagnet_auth::access::models::NoAmbientGrant;
use dagnet_auth::access::models::PermissionScope;
use dagnet_auth::access::types::AccessAction;
use uuid::Uuid;

use dagnet_auth::access::main::administrators::apply_change::apply_change;
use dagnet_auth::access::main::decisions::begin_authorized::begin_authorized;
use dagnet_auth::access::models::AdministratorChange;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use dagnet_store::store::models::TransactionMode;

pub async fn change_administrator<A: AccessAction>(
    store: &ControlStore,
    (context, actor): (&AuditContext, Uuid),
    (principal_id, change): (Uuid, AdministratorChange),
) -> Result<bool, ControlError> {
    let (transaction, context) = begin_authorized(
        (store, TransactionMode::Write),
        (context, actor),
        &PermissionScope::<A>::action(
            match change {
                AdministratorChange::Grant | AdministratorChange::Revoke => A::ROLE_ASSIGN,
                AdministratorChange::Disable | AdministratorChange::Enable => A::USER_MANAGE,
            },
            None,
        ),
        NoAmbientGrant,
    )
    .await?;
    apply_change(transaction, &context, (principal_id, change)).await
}
