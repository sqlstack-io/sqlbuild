//! A worker's queued lifecycle changes, applied in order a few writer turns at a time.

use chrono::{DateTime, SubsecRound, TimeDelta, Utc};

use crate::run_core::runs::_helpers::lifecycle::change_run::change_run_in;
use crate::runs::constants::RUN_CHANGES_PER_TURN;
use crate::runs::models::RunChangeRequest;
use dagnet_server::runs::models::RunAuthority;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::write::write;
use dagnet_store::store::models::ControlStore;

/// Apply `requests` in order, `RUN_CHANGES_PER_TURN` to a writer turn, so other writers go between turns; a batch of at most that many is one transaction, all or none, which the scheduler relies on to end a run together with its lost worker's nodes; each answer says whether its change was new, so a retried batch, including one a failure cut short after some turns, is stored once. Each change is stamped with its own, strictly later time than the one before, at the store's microsecond precision, so what is read back by time, such as `ctx.log` lines, keeps the worker's order. A failure links under `origin`, the address people reach the UI at.
pub async fn change_run_batch(
    store: &ControlStore,
    (authority, requests): (RunAuthority<'_>, &[RunChangeRequest]),
    origin: Option<&str>,
) -> Result<Vec<bool>, ControlError> {
    let mut applied = Vec::with_capacity(requests.len());
    let mut previous: Option<DateTime<Utc>> = None;
    for turn in requests.chunks(RUN_CHANGES_PER_TURN) {
        let answers;
        (answers, previous) = write(store, |mut transaction| async move {
            let mut answers = Vec::with_capacity(turn.len());
            let mut previous = previous;
            for request in turn {
                if let Some(previous) = previous {
                    transaction.now = transaction
                        .now
                        .max(previous.trunc_subsecs(6) + TimeDelta::microseconds(1));
                }
                let changed;
                (transaction, changed) = change_run_in::<crate::runs::models::SqlRunHost>(
                    transaction,
                    (authority, request),
                    origin,
                )
                .await?;
                answers.push(changed);
                previous = Some(transaction.now);
            }
            Ok((transaction, (answers, previous)))
        })
        .await?;
        applied.extend(answers);
    }
    Ok(applied)
}
