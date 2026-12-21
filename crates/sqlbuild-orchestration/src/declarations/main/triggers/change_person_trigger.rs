//! A trigger override needs its permission on every node of the trigger's scope; turning a sensor on with a skip also needs reset_cursor there.

use uuid::Uuid;

use crate::declarations::_helpers::operator_change::change_trigger_in;
use crate::declarations::_helpers::trigger_scope::authorize_trigger_change;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::scheduler::models::TriggerChangeRequest;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, TransactionMode};

pub async fn change_person_trigger(
    store: &ControlStore,
    who: (&AuditContext, Uuid),
    request: &TriggerChangeRequest,
) -> Result<bool, ControlError> {
    let (transaction, (context, request)) =
        authorize_trigger_change(begin(store, TransactionMode::Write).await?, who, request).await?;
    let (transaction, applied) = change_trigger_in(transaction, &context, &request).await?;
    commit(transaction).await?;
    Ok(applied)
}
