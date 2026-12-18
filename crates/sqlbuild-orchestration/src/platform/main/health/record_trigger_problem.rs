//! The scheduler, publication and stored-event readers record a health problem as one event per episode.

use chrono::{DateTime, Utc};

use crate::platform::main::health::record_trigger_problems::record_trigger_problems;
use crate::platform::models::PlatformEvent;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// Record `event`, a problem; the same `episode`, or payload when none, and `incident` again add nothing, so the first payload stays.
pub(crate) async fn record_trigger_problem(
    transaction: ControlTransaction,
    (event, episode, incident): (PlatformEvent, Option<PlatformEvent>, Option<DateTime<Utc>>),
) -> Result<ControlTransaction, ControlError> {
    record_trigger_problems(transaction, vec![(event, episode, incident)]).await
}
