//! Retry-safe facts, lifecycle projection and terminal claim release form one transaction.

use crate::runs::_helpers::lifecycle::changes::{check_finish, transition, validate_authority};
use crate::runs::_helpers::lifecycle::publish_change::publish_change;
use crate::runs::models::RunChangeRequest;
use dagnet_server::runs::main::changes::apply_event::apply_event;
use dagnet_server::runs::models::RunAuthority;
use dagnet_server::runs::models::RunEvent;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;
/// Use authenticated authority, terminal unclaimed cancellation and `origin` (else the lease's) for failure links, in one transaction.
/// Boxing publication keeps projection and retry futures off the scheduler's launch stack.
pub(crate) async fn change_run_in(
    transaction: ControlTransaction,
    (authority, request): (RunAuthority<'_>, &RunChangeRequest),
    origin: Option<&str>,
) -> Result<(ControlTransaction, bool), ControlError> {
    validate_authority(authority, request)?;
    let event = RunEvent {
        run_id: request.run_id,
        event_id: request.event_id,
        claim_id: request.claim_id,
        transition: transition(request),
    };
    apply_event(
        transaction,
        (authority, origin),
        (&event, request),
        (
            async |transaction| check_finish(transaction, request).await,
            async |transaction, state, origin| {
                Box::pin(publish_change(transaction, (request, state), origin)).await
            },
        ),
    )
    .await
}
