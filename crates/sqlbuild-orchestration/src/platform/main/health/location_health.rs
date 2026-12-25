//! Read bounded recent observations and instance liveness; consumers derive freshness.

use uuid::Uuid;

use crate::platform::models::LocationHealthReport;
use crate::runs::models::SqlRunHost;
use dagnet_server::location_health::main::recent_health::recent_health;
use dagnet_server::location_health::models::Observation;
use dagnet_server::problems::main::observed::observed;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, TransactionMode};

/// Every target's observations, or only `target`'s with the server's record of its failed plan of what changed.
pub async fn location_health(
    store: &ControlStore,
    (location_id, target): (Uuid, Option<&str>),
) -> Result<Vec<Observation<LocationHealthReport>>, ControlError> {
    let transaction = begin(store, TransactionMode::Read).await?;
    let (transaction, observations) = match target {
        Some(target) => observed::<SqlRunHost>(transaction, (location_id, target)).await?,
        None => recent_health(transaction, location_id, None).await?,
    };
    commit(transaction).await?;
    Ok(observations)
}
