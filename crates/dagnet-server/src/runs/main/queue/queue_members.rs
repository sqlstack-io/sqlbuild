use crate::runs::_helpers::queued::project_queued_runs;
use crate::runs::constants::QUEUED_EVENT_KINDS;
use crate::runs::models::QueuedRun;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;
use serde_json::Value;
use serde_json::json;
use uuid::Uuid;
/// Queue already frozen runs without expanding their membership again.
pub async fn queue_members<R: serde::Serialize + crate::runs::types::AdmissionRequest>(
    transaction: ControlTransaction,
    requests: &[&R],
    project: impl Fn(&R) -> QueuedRun<'_>,
    append_run_events: impl AsyncFnOnce(
        ControlTransaction,
        Vec<((Uuid, Uuid), &'static str, Value)>,
    ) -> Result<(ControlTransaction, Vec<i64>), ControlError>,
) -> Result<ControlTransaction, ControlError> {
    let mut events: Vec<((Uuid, Uuid), &str, Value)> = Vec::new();
    for request in requests {
        for kind in QUEUED_EVENT_KINDS {
            let event_id = Uuid::new_v5(&request.admission().run_id, kind.as_bytes());
            events.push((
                (request.admission().run_id, event_id),
                kind,
                json!({"request": request}),
            ));
        }
    }
    let (transaction, cursors) = append_run_events(transaction, events).await?;
    let queued: Vec<(&R, i64)> = requests
        .iter()
        .zip(cursors.chunks(QUEUED_EVENT_KINDS.len()))
        .map(|(request, cursors)| {
            let cursor = cursors.last().ok_or_else(|| {
                ControlError::Invalid("queued event has no storage cursor".into())
            })?;
            Ok((*request, *cursor))
        })
        .collect::<Result<_, ControlError>>()?;
    project_queued_runs(transaction, &queued, project).await
}
