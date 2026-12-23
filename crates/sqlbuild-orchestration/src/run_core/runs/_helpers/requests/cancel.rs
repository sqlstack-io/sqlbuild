//! Cancellation derives scope and actor from durable execution inputs and live authentication.

use uuid::Uuid;

use crate::run_core::runs::main::lifecycle::change_run_in::change_run_in;
use crate::run_core::runs::types::{ChangeRequestFields, RunChangeKind, RunHost};
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::runs::models::RunAuthority;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// Publish `context`'s cancel of run `run_id` with its audit; a forced one only while the run is already being cancelled.
pub(crate) async fn request_cancel<H: RunHost>(
    transaction: ControlTransaction,
    context: &AuditContext,
    (run_id, event_id, reason): (Uuid, Uuid, &str),
    force: bool,
) -> Result<(ControlTransaction, bool), ControlError> {
    let actor: String = context.actor.clone();
    let reason: String = reason.to_owned();
    let change = if force {
        H::Change::force_cancel_requested(actor, reason)
    } else {
        H::Change::cancel_requested(actor, reason)
    };
    change_run_in::<H>(
        transaction,
        (
            RunAuthority::Operator(context),
            &H::ChangeRequest::server_change(event_id, (run_id, None), change),
        ),
        None,
    )
    .await
}
