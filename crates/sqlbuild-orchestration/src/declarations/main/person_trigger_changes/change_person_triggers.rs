//! Turning several triggers on or off at once is all or nothing: every change is authorized, and none applies while a sensor one would turn on needs a choice of catching up or skipping.

use uuid::Uuid;

use crate::credentials::models::AuditContext;
use crate::declarations::_helpers::operator_change::{change_trigger_in, choice_needed};
use crate::declarations::_helpers::trigger_scope::authorize_trigger_change;
use crate::declarations::models::{TriggerBatchOutcome, TriggerChange, TriggerChangeRequest};
use crate::sensors::models::SensorChoiceNeeded;
use crate::store::errors::ControlError;
use crate::store::main::{begin::begin, commit::commit};
use crate::store::models::{ControlStore, TransactionMode};

/// Apply `requests` in one transaction, or none of them; only enable, pause and reset_default batch.
pub async fn change_person_triggers(
    store: &ControlStore,
    who: (&AuditContext, Uuid),
    requests: &[TriggerChangeRequest],
) -> Result<TriggerBatchOutcome, ControlError> {
    if requests.iter().any(|request| {
        !matches!(
            request.change,
            TriggerChange::Enable { .. }
                | TriggerChange::Pause
                | TriggerChange::ResetDefault { .. }
        )
    }) {
        return Err(ControlError::Invalid(
            "only enable, pause and reset_default change several triggers at once".into(),
        ));
    }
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
