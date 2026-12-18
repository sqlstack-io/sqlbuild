//! The scheduler, publication and stored-event readers record a health problem as one event per episode.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::platform::_helpers::health::observations::observe_batch;
use crate::platform::models::PlatformEvent;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::ControlTransaction;

pub(crate) async fn record_trigger_problems(
    transaction: ControlTransaction,
    problems: Vec<(PlatformEvent, Option<PlatformEvent>, Option<DateTime<Utc>>)>,
) -> Result<ControlTransaction, ControlError> {
    if problems.is_empty() {
        return Ok(transaction);
    }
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
    observe_batch(transaction, installation_id, problems).await
}
