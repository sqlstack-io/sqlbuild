//! Turning several triggers on or off at once is all or nothing: every change is authorized, and none applies while a sensor one would turn on needs a choice of catching up or skipping.

use uuid::Uuid;

use crate::declarations::_helpers::operator_change::{
    change_trigger_in, check_batch, choice_needed,
};
use crate::declarations::_helpers::trigger_scope::authorize_trigger_change;
use dagnet_server::scheduler::models::{TriggerBatchOutcome, TriggerChangeRequest};

use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::scheduler::models::SensorChoiceNeeded;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, TransactionMode};

/// Apply `requests` in one transaction, or none of them; only enable, pause and reset_default batch, each on its own trigger.
pub async fn change_person_triggers(
    store: &ControlStore,
    who: (&AuditContext, Uuid),
    requests: &[TriggerChangeRequest],
) -> Result<TriggerBatchOutcome, ControlError> {
    check_batch(requests)?;
    let mut transaction = begin(store, TransactionMode::Write).await?;
    let mut authorized = Vec::with_capacity(requests.len());
    for request in requests {
        let change;
        (transaction, change) = authorize_trigger_change(transaction, who, request).await?;
        authorized.push(change);
    }
    let mut needed: Vec<SensorChoiceNeeded> = Vec::new();
    for (_, request) in &authorized {
        let sensor;
        (transaction, sensor) = choice_needed(transaction, request).await?;
        needed.extend(sensor);
    }
    if !needed.is_empty() {
        commit(transaction).await?;
        return Ok(TriggerBatchOutcome::ChoiceNeeded(needed));
    }
    let mut applied = Vec::with_capacity(authorized.len());
    for (context, request) in &authorized {
        let done;
        (transaction, done) = change_trigger_in(transaction, context, request).await?;
        applied.push(done);
    }
    commit(transaction).await?;
    Ok(TriggerBatchOutcome::Applied(applied))
}
