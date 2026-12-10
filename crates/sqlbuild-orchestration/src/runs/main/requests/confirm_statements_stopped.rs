//! A person confirms a lost run's warehouse statements stopped, clearing every node it still blocks.

use uuid::Uuid;

use crate::credentials::models::AuditContext;
use crate::runs::_helpers::requests::confirm_stopped::{confirm_stopped_by, confirm_stopped_in};
use crate::runs::models::{ConfirmStoppedRequest, ConfirmedStopped};
use crate::store::errors::ControlError;
use crate::store::main::write::write;
use crate::store::models::ControlStore;

/// The nodes the confirmation cleared; replaying it returns them again, unapplied.
pub async fn confirm_statements_stopped(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
    (run_id, request): (Uuid, &ConfirmStoppedRequest),
) -> Result<ConfirmedStopped, ControlError> {
    write(store, |transaction| {
        confirm_stopped_in(transaction, credentials, (run_id, request))
    })
    .await
}

/// The control-store owner's confirmation, through privileged database access, with no person check.
pub async fn confirm_statements_stopped_as_owner(
    store: &ControlStore,
    context: &AuditContext,
    (run_id, request): (Uuid, &ConfirmStoppedRequest),
) -> Result<ConfirmedStopped, ControlError> {
    write(store, |transaction| {
        confirm_stopped_by(transaction, context, (run_id, request))
    })
    .await
}
