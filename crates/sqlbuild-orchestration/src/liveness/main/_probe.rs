//! Check the control database every few seconds, and read which locations there are, so health is current without a request.

use dagnet_server::health::models::StoredLocationReport;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query_records::query_records;
use dagnet_store::store::models::ControlStore;
use dagnet_store::store::models::TransactionMode;
use dagnet_store::store_notes::main::note_session_cut_off::note_session_cut_off;

/// Every active location with its instances' newest report. Unlike a page's read, the probe's own small read stopped at the statement limit says the database is struggling, so it is kept as a cut-off session for the next round to report.
pub(in crate::liveness) async fn active_locations(
    store: &ControlStore,
) -> Result<Vec<StoredLocationReport>, ControlError> {
    let transaction = begin(store, TransactionMode::Read).await?;
    let (transaction, locations) = query_records(
        transaction,
        "SELECT l.location_id, l.name, \
         (SELECT MAX(i.last_seen_at) FROM sqb_location_instances i WHERE i.location_id=l.location_id) AS last_seen_at \
         FROM sqb_locations l WHERE l.archived_at IS NULL ORDER BY l.name",
        Vec::new(),
    )
    .await
    .inspect_err(|error| {
        if let ControlError::ReadTimedOut(error) = error {
            note_session_cut_off(store, error);
        }
    })?;
    commit(transaction).await?;
    Ok(locations)
}
