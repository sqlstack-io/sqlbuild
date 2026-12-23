//! Retry-safe facts, lifecycle projection and terminal claim release form one transaction.

use crate::run_core::runs::_helpers::lifecycle::changes::{
    check_finish, transition, validate_authority,
};
use crate::run_core::runs::_helpers::lifecycle::publish_change::publish_change;
use crate::run_core::runs::types::{ChangeRequestFields, RunHost};
use dagnet_server::runs::main::changes::apply_event::apply_event;
use dagnet_server::runs::models::RunAuthority;
use dagnet_server::runs::models::RunEvent;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// Boxing publication keeps projection and retry futures off the scheduler's launch stack.
pub(crate) async fn change_run_in<H: RunHost>(
    transaction: ControlTransaction,
    (authority, request): (RunAuthority<'_>, &H::ChangeRequest),
    origin: Option<&str>,
) -> Result<(ControlTransaction, bool), ControlError> {
    validate_authority(authority, request)?;
    let event = RunEvent {
        run_id: request.run_id(),
        event_id: request.event_id(),
        claim_id: request.claim_id(),
        transition: transition(request),
    };
    apply_event(
        transaction,
        (authority, origin),
        (&event, request),
        (
            async |transaction| check_finish::<H, _>(transaction, request).await,
            async |transaction, state, origin| {
                Box::pin(publish_change::<H>(transaction, (request, state), origin)).await
            },
        ),
    )
    .await
}
