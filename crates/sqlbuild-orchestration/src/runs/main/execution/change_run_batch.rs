//! A worker's queued lifecycle changes, applied in order in one transaction.

use crate::runs::_helpers::lifecycle::change_run::change_run_in;
use crate::runs::models::{RunAuthority, RunChangeRequest};
use crate::store::errors::ControlError;
use crate::store::main::write::write;
use crate::store::models::ControlStore;

/// Apply `requests` in order, all or none; each answer says whether its change was new, so a retried batch is stored once. A failure links under `origin`, the address people reach the UI at.
pub async fn change_run_batch(
    store: &ControlStore,
    (authority, requests): (RunAuthority<'_>, &[RunChangeRequest]),
    origin: Option<&str>,
) -> Result<Vec<bool>, ControlError> {
    write(store, |mut transaction| async move {
        let mut applied = Vec::with_capacity(requests.len());
        for request in requests {
            let changed;
            (transaction, changed) = change_run_in(transaction, (authority, request), origin).await?;
            applied.push(changed);
        }
        Ok((transaction, applied))
    })
    .await
}
