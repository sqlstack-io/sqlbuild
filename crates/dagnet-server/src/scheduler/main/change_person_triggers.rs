//! Turning several triggers on or off at once is all or nothing: every change is authorized, and none applies while a sensor one would turn on needs a choice of catching up or skipping.

use crate::scheduler::models::TriggerChange;
use std::collections::BTreeSet;
use uuid::Uuid;

use crate::scheduler::models::{TriggerBatchOutcome, TriggerChangeRequest};

use crate::scheduler::models::SensorChoiceNeeded;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, TransactionMode};

/// Apply `requests` in one transaction, or none of them; only enable, pause and reset_default batch, each on its own trigger.
pub async fn change_person_triggers<A: crate::scheduler::types::TriggerOperator>(
    store: &ControlStore,
    who: (&AuditContext, Uuid),
    requests: &[TriggerChangeRequest],
) -> Result<TriggerBatchOutcome, ControlError> {
    check_batch(requests)?;
    let mut transaction = begin(store, TransactionMode::Write).await?;
    let mut authorized = Vec::with_capacity(requests.len());
    for request in requests {
        let change;
        (transaction, change) = A::authorize(transaction, who, request).await?;
        authorized.push(change);
    }
    let mut needed: Vec<SensorChoiceNeeded> = Vec::new();
    for (_, request) in &authorized {
        let sensor;
        (transaction, sensor) = A::choice_needed(transaction, request).await?;
        needed.extend(sensor);
    }
    if !needed.is_empty() {
        commit(transaction).await?;
        return Ok(TriggerBatchOutcome::ChoiceNeeded(needed));
    }
    let mut applied = Vec::with_capacity(authorized.len());
    for (context, request) in &authorized {
        let done;
        (transaction, done) = A::apply(transaction, context, request).await?;
        applied.push(done);
    }
    commit(transaction).await?;
    Ok(TriggerBatchOutcome::Applied(applied))
}
/// Refuse a batch with a change other than enable, pause or reset_default, or two changes to one trigger.
fn check_batch(requests: &[TriggerChangeRequest]) -> Result<(), ControlError> {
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
    let mut triggers: BTreeSet<Uuid> = BTreeSet::new();
    if !requests
        .iter()
        .all(|request| triggers.insert(request.trigger_id))
    {
        return Err(ControlError::Invalid(
            "a batch changes each trigger at most once".into(),
        ));
    }
    Ok(())
}
