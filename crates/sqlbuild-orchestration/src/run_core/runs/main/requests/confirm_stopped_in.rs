//! A person, or the control-store owner, confirms a lost run's warehouse statements stopped, which clears every node it still blocks, recorded on the run and in the audit log.

use crate::run_core::lost_runs::models::{ConfirmStoppedRequest, ConfirmedStopped};
use crate::run_core::runs::_helpers::requests::confirm_stopped::confirm_stopped;
use crate::run_core::runs::types::RunHost;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;
use uuid::Uuid;

/// A confirmation that run `run_id`'s statements stopped: a person's is authorized as cancelling the run, and omitting the person is only for trusted callers that own the control store. Refused unless the scheduler ended the run as lost and it still blocks a node. A replay returns the nodes the first confirmation cleared.
pub(crate) async fn confirm_stopped_in<H: RunHost>(
    transaction: ControlTransaction,
    (context, credentials): (&AuditContext, Option<Uuid>),
    (run_id, request): (Uuid, &ConfirmStoppedRequest),
) -> Result<(ControlTransaction, ConfirmedStopped), ControlError> {
    confirm_stopped::<H>(transaction, (context, credentials), (run_id, request)).await
}
