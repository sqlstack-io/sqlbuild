//! Lifecycle facts share Recall's invocation sequence and transaction.

use chrono::{DateTime, Utc};
use serde_json::Value;
use uuid::Uuid;

use crate::store_recall::main::append_control_event::append_control_event;
use crate::store_recall::main::append_control_events::append_control_events;
use crate::store_recall::main::append_control_events_of_runs::append_control_events_of_runs;
use crate::store_recall::models::RecallAppendOutcome;
use dagnet_server::changes::models::Change;
use dagnet_server::events::models::ControlEvent;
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

/// Events that change runs, of any number of runs, in statements that do not grow with their number, as `append_run_event` appends each in turn: each run's events follow its last stored one, in the order given. Each event's storage cursor, in order; an event the store already holds is settled as `append_run_event` settles it.
pub(crate) async fn append_run_events(
    transaction: ControlTransaction,
    events: Vec<((Uuid, Uuid), &str, Value)>,
) -> Result<(ControlTransaction, Vec<i64>), ControlError> {
    let now = transaction.now;
    let runs: Vec<Uuid> = events.iter().map(|((run_id, _), _, _)| *run_id).collect();
    let events: Vec<ControlEvent<'_>> = events
        .into_iter()
        .map(|(ids, kind, payload)| scheduler_event(ids, kind, (now, payload)))
        .collect();
    let (mut transaction, outcomes) = append_control_events_of_runs(transaction, events).await?;
    let mut cursors: Vec<i64> = Vec::with_capacity(outcomes.len());
    for (run_id, outcome) in runs.into_iter().zip(outcomes) {
        let cursor;
        (transaction, cursor) = settle(transaction, Change::Run(run_id), outcome)?;
        cursors.push(cursor);
    }
    Ok((transaction, cursors))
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
    let invocation_id = invocation(run_id);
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
    let event = scheduler_event((run_id, event_id), kind, (transaction.now, payload));
    let (transaction, outcome) = append_control_event(transaction, event).await?;
    settle(transaction, change(run_id), outcome)
}

/// The scheduler's event `kind` about `run_id`, in the run's own invocation.
fn scheduler_event(
    (run_id, event_id): (Uuid, Uuid),
    kind: &str,
    (occurred_at, payload): (DateTime<Utc>, Value),
) -> ControlEvent<'_> {
    ControlEvent {
        event_id,
        invocation_id: invocation(run_id),
        event_type: kind,
        producer: "scheduler",
        occurred_at,
        run_id: Some(run_id),
        payload,
    }
}

/// The invocation the scheduler's events about `run_id` belong to.
fn invocation(run_id: Uuid) -> String {
    format!("scheduler/{run_id}")
}

/// An appended event's storage cursor; a newly stored event marks `change`, and one conflicting with what the store holds fails.
fn settle(
    mut transaction: ControlTransaction,
    change: Change,
    outcome: RecallAppendOutcome,
) -> Result<(ControlTransaction, i64), ControlError> {
    if outcome.conflict.is_some() {
        return Err(ControlError::Invalid(
            "run event conflicts with a durable fact".into(),
        ));
    }
    let cursor = outcome
        .storage_id
        .ok_or_else(|| ControlError::Invalid("run event has no storage cursor".into()))?;
    if outcome.inserted {
        transaction.changes.insert(change);
    }
    Ok((transaction, cursor))
}
