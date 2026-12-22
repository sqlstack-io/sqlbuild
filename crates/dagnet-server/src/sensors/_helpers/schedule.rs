//! When a due sensor's next tick may start: resume the one in flight, wait out a failure, or find its event; a newest tick that no longer decodes counts as none.

use chrono::{DateTime, TimeDelta, Utc};

use crate::sensors::_helpers::attempts::defer_sensor;
use crate::sensors::main::{append_evaluation::append_evaluation, commit_cursor::commit_cursor};
use crate::sensors::models::{
    AbandonReason, DueSensor, EventScope, NextEvent, PreviousTick, SensorCursor,
    SensorEvaluationOutcome,
};
use crate::sensors::types::{LastAttempt, Sensor};
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// What the newest tick leaves for this one; an in-flight tick that no longer fits is recorded as abandoned.
pub(in crate::sensors) async fn previous_tick<D: Sensor>(
    mut transaction: ControlTransaction,
    lease: &SchedulerLease,
    (sensor, cursor): (&DueSensor<D>, &SensorCursor),
    (interval, previous): (TimeDelta, Option<LastAttempt<D>>),
) -> Result<(ControlTransaction, PreviousTick<D, D::Event>), ControlError> {
    let (previous, terminal) = match previous {
        None => return Ok((transaction, PreviousTick::Proceed)),
        Some(Err(_)) => return Ok((transaction, PreviousTick::Recheck)),
        Some(Ok(previous)) => previous,
    };
    if terminal.is_none() {
        if previous.request.epoch == lease.epoch
            && previous.request.snapshot_id == sensor.snapshot_id
            && &previous.request.cursor == cursor
        {
            return Ok((
                transaction,
                PreviousTick::Resume(Box::new(previous.request)),
            ));
        }
        let reason = if previous.request.epoch != lease.epoch {
            AbandonReason::LeaderChanged
        } else if previous.request.snapshot_id != sensor.snapshot_id {
            AbandonReason::Republished
        } else {
            AbandonReason::CursorReset
        };
        transaction = append_evaluation(
            transaction,
            &previous.request,
            SensorEvaluationOutcome::Abandoned { reason },
        )
        .await?;
    }
    let retry_now = match terminal.as_deref() {
        None => previous.request.epoch == lease.epoch,
        Some(SensorEvaluationOutcome::ABANDONED) => true,
        Some(SensorEvaluationOutcome::COMPLETED) => previous.request.event.is_some(),
        Some(_) => false,
    };
    let next = previous.request.requested_at + interval;
    if !retry_now && next > transaction.now {
        return Ok((transaction, PreviousTick::Wait(next)));
    }
    Ok((transaction, PreviousTick::Proceed))
}

/// The event the tick is for and the cursor past it, `(None, None)` for a polling sensor; `None` defers a sensor with nothing to deliver.
pub(in crate::sensors) async fn tick_event<D: Sensor>(
    transaction: ControlTransaction,
    scope: EventScope<'_>,
    (sensor, cursor): (&DueSensor<D>, &SensorCursor),
    interval: TimeDelta,
) -> Result<
    (
        ControlTransaction,
        Option<(Option<D::Event>, Option<SensorCursor>)>,
    ),
    ControlError,
> {
    let (mut transaction, found) = sensor
        .definition_json
        .next(transaction, scope, cursor)
        .await?;
    let Some(found) = found else {
        return Ok((transaction, Some((None, None))));
    };
    match found {
        NextEvent::Found {
            event,
            cursor_after,
        } => Ok((transaction, Some((Some(*event), Some(cursor_after))))),
        NextEvent::Nothing {
            cursor: moved,
            more,
        } => {
            if &moved != cursor {
                transaction = commit_cursor(transaction, sensor.trigger_id, &moved).await?;
            }
            let next: DateTime<Utc> = if more {
                transaction.now
            } else {
                transaction.now + interval
            };
            Ok((
                defer_sensor(transaction, sensor.trigger_id, next).await?,
                None,
            ))
        }
    }
}
