//! Publish request facts, queued facts and initial node projections in the caller's transaction.

use serde_json::{Value, json};
use uuid::Uuid;

use crate::runs::_helpers::lifecycle::events::append_run_events;
use crate::runs::_helpers::lifecycle::queued::project_queued_runs;
use crate::runs::_helpers::requests::job::frozen_group_children;
use crate::runs::constants::QUEUED_EVENT_KINDS;
use crate::runs::models::{RunKind, RunRequest};
use crate::store::errors::ControlError;
use crate::store::models::ControlTransaction;

/// `request`, and a group's members after it, queued together in statements that do not grow with the number of members.
pub(crate) async fn queue_run(
    transaction: ControlTransaction,
    request: &RunRequest,
) -> Result<ControlTransaction, ControlError> {
    let (transaction, children) = if request.kind == RunKind::JobGroup {
        frozen_group_children(transaction, request).await?
    } else {
        (transaction, Vec::new())
    };
    let requests: Vec<&RunRequest> = std::iter::once(request).chain(&children).collect();
    let mut events: Vec<((Uuid, Uuid), &str, Value)> = Vec::new();
    for request in &requests {
        for kind in QUEUED_EVENT_KINDS {
            let event_id = Uuid::new_v5(&request.run_id, kind.as_bytes());
            events.push((
                (request.run_id, event_id),
                kind,
                json!({"request": request}),
            ));
        }
    }
    let (transaction, cursors) = append_run_events(transaction, events).await?;
    let queued: Vec<(&RunRequest, i64)> = requests
        .into_iter()
        .zip(cursors.chunks(QUEUED_EVENT_KINDS.len()))
        .map(|(request, cursors)| {
            let cursor = cursors.last().ok_or_else(|| {
                ControlError::Invalid("queued event has no storage cursor".into())
            })?;
            Ok((request, *cursor))
        })
        .collect::<Result<_, ControlError>>()?;
    project_queued_runs(transaction, &queued).await
}
