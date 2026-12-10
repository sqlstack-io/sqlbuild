//! A person, or the control-store owner, confirms a lost run's warehouse statements stopped, clearing every node it still blocks.

use uuid::Uuid;

use crate::credentials::models::AuditContext;
use crate::lost_runs::models::{ConfirmStoppedRequest, ConfirmedStopped};
use crate::runs::_helpers::requests::confirm_stopped::confirm_stopped_in;
use crate::store::errors::ControlError;
use crate::store::main::write::write;
use crate::store::models::ControlStore;

/// The nodes the confirmation cleared; replaying it returns them again, unapplied. Omit the person only for trusted callers that directly own the control store.
pub async fn confirm_statements_stopped(
    store: &ControlStore,
    credentials: (&AuditContext, Option<Uuid>),
    (run_id, request): (Uuid, &ConfirmStoppedRequest),
) -> Result<ConfirmedStopped, ControlError> {
    write(store, |transaction| {
        confirm_stopped_in(transaction, credentials, (run_id, request))
    })
    .await
}
