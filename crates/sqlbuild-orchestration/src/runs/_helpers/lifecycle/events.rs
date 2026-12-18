//! Lifecycle facts share Recall's invocation sequence and transaction.

use serde_json::Value;
use uuid::Uuid;

use crate::changes::models::Change;
use crate::store_recall::main::append_control_event::append_control_event;
use crate::store_recall::main::append_control_events::append_control_events;
use crate::store_recall::models::ControlEvent;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// An event that changes the run itself, such as its status; listings of runs reload on it.
pub(crate) async fn append_run_event(
    transaction: ControlTransaction,
    ids: (Uuid, Uuid),
    kind: &str,
    payload: Value,
) -> Result<(ControlTransaction, i64), ControlError> {
    append(transaction, ids, (kind, Change::Run), payload).await
}

/// An event about work inside the run, such as a node finishing; only pages following the run hear of it.
pub(crate) async fn append_run_progress(
    transaction: ControlTransaction,
    ids: (Uuid, Uuid),
    kind: &str,
    payload: Value,
) -> Result<(ControlTransaction, i64), ControlError> {
    append(transaction, ids, (kind, Change::RunProgress), payload).await
}

/// Many new progress events of one run in a fixed number of statements, as `append_run_progress` appends each; each event's storage cursor, in order.
pub(crate) async fn append_run_progresses(
    transaction: ControlTransaction,
    run_id: Uuid,
    events: Vec<(Uuid, &str, Value)>,
) -> Result<(ControlTransaction, Vec<i64>), ControlError> {
    let invocation_id = format!("scheduler/{run_id}");
    let occurred_at = transaction.now;
    let events: Vec<ControlEvent<'_>> = events
        .into_iter()
        .map(|(event_id, kind, payload)| ControlEvent {
            event_id,
            invocation_id: invocation_id.clone(),
            event_type: kind,
            producer: "scheduler",
            occurred_at,
            run_id: Some(run_id),
            payload,
        })
        .collect();
    let (mut transaction, cursors) =
        append_control_events(transaction, (&invocation_id, events)).await?;
    if !cursors.is_empty() {
        transaction.changes.insert(Change::RunProgress(run_id));
    }
    Ok((transaction, cursors))
}

async fn append(
    transaction: ControlTransaction,
    (run_id, event_id): (Uuid, Uuid),
    (kind, change): (&str, fn(Uuid) -> Change),
    payload: Value,
) -> Result<(ControlTransaction, i64), ControlError> {
    let event = ControlEvent {
        event_id,
        invocation_id: format!("scheduler/{run_id}"),
        event_type: kind,
        producer: "scheduler",
        occurred_at: transaction.now,
        run_id: Some(run_id),
        payload,
    };
    let (mut transaction, outcome) = append_control_event(transaction, event).await?;
    if outcome.conflict.is_some() {
        return Err(ControlError::Invalid(
            "run event conflicts with a durable fact".into(),
        ));
    }
    let cursor = outcome
        .storage_id
        .ok_or_else(|| ControlError::Invalid("run event has no storage cursor".into()))?;
    if outcome.inserted {
        transaction.changes.insert(change(run_id));
    }
    Ok((transaction, cursor))
}
