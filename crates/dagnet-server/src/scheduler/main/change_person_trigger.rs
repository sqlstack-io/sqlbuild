//! A trigger override needs its permission on every node of the trigger's scope; turning a sensor on with a skip also needs reset_cursor there.

use uuid::Uuid;

use crate::scheduler::models::TriggerChangeRequest;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, TransactionMode};

pub async fn change_person_trigger<A: crate::scheduler::types::TriggerOperator>(
    store: &ControlStore,
    who: (&AuditContext, Uuid),
    request: &TriggerChangeRequest,
) -> Result<bool, ControlError> {
    let (transaction, (context, request)) =
        A::authorize(begin(store, TransactionMode::Write).await?, who, request).await?;
    let (transaction, applied) = A::apply(transaction, &context, &request).await?;
    commit(transaction).await?;
    Ok(applied)
}
