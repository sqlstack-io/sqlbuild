//! A worker's queued lifecycle changes, applied in order in one transaction.

use chrono::{SubsecRound, TimeDelta, Utc};

use crate::runs::_helpers::lifecycle::change_run::change_run_in;
use crate::runs::models::{RunAuthority, RunChangeRequest};
use crate::store::errors::ControlError;
use crate::store::main::write::write;
use crate::store::models::ControlStore;

/// Apply `requests` in order, all or none; each answer says whether its change was new, so a retried batch is stored once. Each change is stamped with its own, strictly later time than the one before, at the store's microsecond precision, so what is read back by time, such as `ctx.log` lines, keeps the worker's order. A failure links under `origin`, the address people reach the UI at.
pub async fn change_run_batch(
    store: &ControlStore,
    (authority, requests): (RunAuthority<'_>, &[RunChangeRequest]),
    origin: Option<&str>,
) -> Result<Vec<bool>, ControlError> {
    write(store, |mut transaction| async move {
        let mut applied = Vec::with_capacity(requests.len());
        for (index, request) in requests.iter().enumerate() {
            if index > 0 {
                let after: chrono::DateTime<Utc> =
                    transaction.now.trunc_subsecs(6) + TimeDelta::microseconds(1);
                transaction.now = Utc::now().trunc_subsecs(6).max(after);
            }
            let changed;
            (transaction, changed) =
                change_run_in(transaction, (authority, request), origin).await?;
            applied.push(changed);
        }
        Ok((transaction, applied))
    })
    .await
}
