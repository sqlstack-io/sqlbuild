//! A run's event metadata needs view on every current node, as its node list does; payloads are never read.

use uuid::Uuid;

use crate::credentials::models::{AuditContext, DefaultRole};
use crate::runs::_helpers::lifecycle::warehouses::{launch_words, launched_run_warehouses};
use crate::runs::constants::RUN_LAUNCHED_EVENT;
use crate::runs::models::RunEventRecord;
use crate::store::errors::ControlError;
use crate::store::models::ControlStore;
use crate::warehouse_history::_helpers::run_recall::{run_events_in, run_read};
use crate::warehouse_history::types::RunEventPage;

/// Events after the storage cursor, oldest first, of the given types or of every type when none are given; `None` when the run is not in this location and target.
pub async fn read_person_run_events(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
    (run, page): ((Uuid, &str, Uuid), RunEventPage<'_>),
    default_role: DefaultRole,
) -> Result<Option<Vec<RunEventRecord>>, ControlError> {
    run_read(
        store,
        credentials,
        (run, default_role, None),
        async |transaction, scope| {
            let (transaction, mut events) = run_events_in(transaction, scope, page).await?;
            // A worker's start line names the warehouses it builds on, as its request and version set them.
            if !events
                .iter()
                .any(|event| event.event_type == RUN_LAUNCHED_EVENT)
            {
                return Ok((transaction, events));
            }
            let (transaction, warehouses) = launched_run_warehouses(transaction, run.2).await?;
            let words: String = launch_words(&warehouses);
            for event in &mut events {
                if event.event_type == RUN_LAUNCHED_EVENT
                    && let Some(message) = &mut event.message
                {
                    message.push_str(&words);
                }
            }
            Ok((transaction, events))
        },
    )
    .await
}
