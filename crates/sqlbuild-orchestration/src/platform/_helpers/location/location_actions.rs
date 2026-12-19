//! Live actions on one location and target, such as connection tests and previews, are authorized and read the same way.

use uuid::Uuid;

use crate::authorization::main::decisions::authorize_person::authorize_person;
use crate::credentials::models::{Action, AuditContext, DefaultRole, PermissionScope};
use crate::store::errors::ControlError;
use crate::store::models::ControlTransaction;

/// No credentials means a trusted direct-store owner, never an HTTP-supplied role.
pub(crate) async fn authorize_location_action(
    transaction: ControlTransaction,
    (context, credentials): (&AuditContext, Option<Uuid>),
    (action, location_id, target): (Action, Uuid, &str),
) -> Result<(ControlTransaction, AuditContext), ControlError> {
    let Some(credentials) = credentials else {
        return Ok((transaction, context.clone()));
    };
    authorize_person(
        transaction,
        (context, credentials),
        &PermissionScope::action(action, Some((location_id, target))),
        DefaultRole::None,
    )
    .await
}
