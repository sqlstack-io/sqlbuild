//! A run's event metadata needs view on every current node, as its node list does; payloads are never read.

use uuid::Uuid;

use crate::runs::constants::RUN_LAUNCHED_EVENT;
use crate::runs::main::listings::launched_run_words::launched_run_words;
use crate::runs::models::RunEventRecord;
use crate::warehouse_history::_helpers::run_recall::run_events_in;
use crate::warehouse_history::types::RunEventPage;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::evidence::main::run_read::run_read;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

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
        (
            run,
            default_role,
            None::<crate::authorization::models::Action>,
        ),
        async |transaction, scope| {
            let (transaction, mut events) = run_events_in(transaction, scope, page).await?;
            if !events
                .iter()
                .any(|event| event.event_type == RUN_LAUNCHED_EVENT)
            {
                return Ok((transaction, events));
            }
            let (transaction, words) = launched_run_words(transaction, run.2).await?;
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
