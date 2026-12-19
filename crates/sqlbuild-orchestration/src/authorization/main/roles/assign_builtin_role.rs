//! Only live installation administrators may assign or revoke additive built-in roles.

use dagnet_auth::access::models::NoAmbientGrant;
use dagnet_auth::access::models::PermissionScope;
use dagnet_auth::access::types::AccessAction;
use uuid::Uuid;

use dagnet_auth::access::main::administrators::assign_role_in::assign_role_in;
use dagnet_auth::access::main::decisions::begin_authorized::begin_authorized;
use dagnet_auth::access::models::RoleAssignmentRequest;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use dagnet_store::store::models::TransactionMode;

pub async fn assign_builtin_role<A: AccessAction>(
    store: &ControlStore,
    (context, credentials): (&AuditContext, Uuid),
    request: &RoleAssignmentRequest,
) -> Result<bool, ControlError> {
    let (transaction, context) = begin_authorized(
        (store, TransactionMode::Write),
        (context, credentials),
        &PermissionScope::<A>::action(A::ROLE_ASSIGN, None),
        NoAmbientGrant,
    )
    .await?;
    assign_role_in(transaction, &context, request).await
}
