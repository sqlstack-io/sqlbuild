//! Liveness is derived across all sessions; an old instance cannot mask a healthy successor, and work for a silent target is refused.

use uuid::Uuid;

use crate::platform::_helpers::health::observations::observe_batch;
use crate::platform::constants::FAILING_LOCATION_PAGE;
use crate::platform::types::PlatformEvent;
use crate::runs::models::SqlRunHost;
use dagnet_server::problems::main::failing_locations::failing_locations;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, TransactionMode};

/// Locations report every 30 seconds; tolerate two missed reports.
pub(crate) async fn scan_location_page(
    store: &ControlStore,
    installation_id: Uuid,
    after: Option<(Uuid, String)>,
) -> Result<Option<(Uuid, String)>, ControlError> {
    let transaction = begin(store, TransactionMode::Write).await?;
    let (transaction, locations) =
        dagnet_server::platform::main::maintenance::silent_targets::silent_targets(
            transaction,
            after,
        )
        .await?;
    let next = locations
        .last()
        .map(|row| (row.location_id, row.target.clone()));
    let mut reports: Vec<_> = Vec::new();
    for location in locations {
        reports.push((
            PlatformEvent::LocationBroken {
                location_id: location.location_id,
                target: location.target,
                last_seen_at: location.last_seen_at,
            },
            None::<PlatformEvent>,
            None,
        ));
    }
    commit(observe_batch(transaction, installation_id, reports).await?).await?;
    Ok(next)
}

/// Every failing location once per failure: the time it was reported tells one failure from the next. Finding them reads every live location, so it takes a read turn; each writer turn records one page.
pub(crate) async fn observe_failing_locations(
    store: &ControlStore,
    installation_id: Uuid,
) -> Result<(), ControlError> {
    let (transaction, (failing, _)) =
        failing_locations::<SqlRunHost>(begin(store, TransactionMode::Read).await?).await?;
    commit(transaction).await?;
    let mut locations = failing.into_iter().peekable();
    while locations.peek().is_some() {
        let transaction = begin(store, TransactionMode::Write).await?;
        let mut reports: Vec<_> = Vec::new();
        for location in locations.by_ref().take(FAILING_LOCATION_PAGE) {
            let incident = Some(location.failed_at);
            reports.push((
                PlatformEvent::LocationFailing {
                    location_id: location.location_id,
                    target: location.target,
                    state: location.state,
                    failed_at: location.failed_at,
                    error: location.error,
                    serving_generation: location.serving.map(|snapshot| snapshot.generation),
                },
                None::<PlatformEvent>,
                incident,
            ));
        }
        commit(observe_batch(transaction, installation_id, reports).await?).await?;
    }
    Ok(())
}
