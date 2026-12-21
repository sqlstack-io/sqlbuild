use crate::sensors::main::last_attempt::last_attempt;
use crate::sensors::main::{append_evaluation::append_evaluation, commit_cursor::commit_cursor};
use crate::sensors::models::{AbandonReason, SensorEvaluationOutcome};
use crate::sensors::models::{EventScope, SensorCursor};
use crate::sensors::types::Sensor;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::ControlTransaction;
use uuid::Uuid;
/// Record the sensor's tick still out as abandoned, so its answer can't queue runs.
pub(in crate::sensors) async fn abandon_in_flight<D: Sensor>(
    transaction: ControlTransaction,
    trigger_id: Uuid,
) -> Result<ControlTransaction, ControlError> {
    let (transaction, last) = last_attempt::<D>(transaction, trigger_id).await?;
    match last {
        Some(Ok((fact, None))) => {
            append_evaluation(
                transaction,
                &fact.request,
                SensorEvaluationOutcome::Abandoned {
                    reason: AbandonReason::Skipped,
                },
            )
            .await
        }
        _ => Ok(transaction),
    }
}

/// Move the cursor past every event there is now, and record each selected source's current event handled, so the sensor is only called with events that arrive later; the cursor it moved to. A polling sensor has no events to skip and keeps its cursor.
pub(in crate::sensors) async fn skip_to_now<D: Sensor>(
    transaction: ControlTransaction,
    scope: EventScope<'_>,
    (definition, cursor): (&D, &SensorCursor),
) -> Result<(ControlTransaction, SensorCursor), ControlError> {
    if !definition.listens() {
        return Ok((transaction, cursor.clone()));
    }
    let (mut transaction, rows) = query(
        transaction,
        "SELECT COALESCE(MAX(storage_id),0) AS newest FROM recall_events",
        Vec::new(),
    )
    .await?;
    let newest: i64 = rows
        .first()
        .and_then(|row| row["newest"].as_i64())
        .unwrap_or_default();
    transaction = definition.skip_unordered(transaction, scope).await?;
    let after = SensorCursor {
        event_storage_id: newest.max(cursor.event_storage_id),
        ..cursor.clone()
    };
    let transaction = commit_cursor(transaction, scope.trigger_id, &after).await?;
    Ok((transaction, after))
}
