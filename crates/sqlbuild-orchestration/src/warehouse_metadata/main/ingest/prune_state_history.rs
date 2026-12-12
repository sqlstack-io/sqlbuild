//! Keep the newest builds of each node and results of each check, a page per writer turn.

use crate::store::errors::ControlError;
use crate::store::models::ControlStore;
use crate::warehouse_metadata::_helpers::mirror_pages::prune_history_page;
use crate::warehouse_metadata::models::{StateHistoryRetention, StateHistoryTable};

/// Remove builds and check results past the limit, one page per writer turn so other writers go between; returns the rows deleted.
pub(crate) async fn prune_state_history(
    store: &ControlStore,
    retention: StateHistoryRetention,
) -> Result<usize, ControlError> {
    let versions = i64::from(retention.kept_versions(store));
    let mut deleted = 0;
    for table in [
        StateHistoryTable::Fingerprints,
        StateHistoryTable::AuditResults,
    ] {
        let mut after = None;
        loop {
            let (rows, next) = prune_history_page(store, (table, versions), after).await?;
            deleted += rows;
            if next.is_none() {
                break;
            }
            after = next;
            tokio::task::yield_now().await;
        }
    }
    Ok(deleted)
}
