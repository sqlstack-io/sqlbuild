//! A worker's queued lifecycle changes, applied in order a few writer turns at a time.

use crate::runs::models::{RunChangeRequest, SqlRunHost};
use dagnet_server::runs::models::RunAuthority;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// Apply `requests` in order a few to a writer turn; each answer says whether its change was new.
pub async fn change_run_batch(
    store: &ControlStore,
    changes: (RunAuthority<'_>, &[RunChangeRequest]),
    origin: Option<&str>,
) -> Result<Vec<bool>, ControlError> {
    crate::run_core::runs::main::execution::change_run_batch::change_run_batch::<SqlRunHost>(
        store, changes, origin,
    )
    .await
}
