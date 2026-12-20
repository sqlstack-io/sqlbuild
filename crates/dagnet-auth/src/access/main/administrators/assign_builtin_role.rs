//! Only live installation administrators may assign or revoke additive built-in roles.

use crate::access::models::NoAmbientGrant;
use crate::access::models::PermissionScope;
use crate::access::types::AccessAction;
use uuid::Uuid;

use crate::access::_helpers::role_assignments::assign_role_in;
use crate::access::main::decisions::begin_authorized::begin_authorized;
use crate::access::models::RoleAssignmentRequest;
use crate::credentials::models::AuditContext;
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
