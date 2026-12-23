//! `cancel_person_run`: a person's cancel of a run, authorized as cancelling it; true when it changed the run.

use crate::run_core::runs::_helpers::requests::cancel::request_cancel;
use crate::run_core::runs::models::CancelRunRequest;
use crate::run_core::runs::types::RunHost;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, TransactionMode};
use uuid::Uuid;

pub(crate) async fn cancel_person_run<H: RunHost>(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
    request: &CancelRunRequest,
) -> Result<bool, ControlError> {
    let (transaction, context) = H::authorize_run_cancel(
        begin(store, TransactionMode::Write).await?,
        credentials,
        request.run_id,
    )
    .await?;
    let (transaction, applied) = request_cancel::<H>(
        transaction,
        &context,
        (request.run_id, request.event_id, &request.reason),
        request.force,
    )
    .await?;
    commit(transaction).await?;
    Ok(applied)
}
