//! The scheduler, publication and stored-event readers record a health problem as one event per episode.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::platform::_helpers::health::observations::observe_episode;
use crate::platform::models::PlatformEvent;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::ControlTransaction;

/// Record `event`, a problem; the same `episode`, or payload when none, and `incident` again add nothing, so the first payload stays.
pub(crate) async fn record_trigger_problem(
    transaction: ControlTransaction,
    (event, episode, incident): (PlatformEvent, Option<PlatformEvent>, Option<DateTime<Utc>>),
) -> Result<ControlTransaction, ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT installation_id FROM sqb_installation WHERE singleton=1",
        vec![],
    )
    .await?;
    let Some(row) = rows.into_iter().next() else {
        return Ok(transaction);
    };
    let installation_id = serde_json::from_value::<Uuid>(row["installation_id"].clone())
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    observe_episode(transaction, installation_id, (event, episode, incident)).await
}
