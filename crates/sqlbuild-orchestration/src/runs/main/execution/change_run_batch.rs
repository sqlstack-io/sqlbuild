//! A worker's queued lifecycle changes, applied in order a few writer turns at a time.

use chrono::{DateTime, SubsecRound, TimeDelta, Utc};

use crate::runs::_helpers::lifecycle::change_run::change_run_in;
use crate::runs::_helpers::lifecycle::node_changes::{batched_node_change, publish_node_changes};
use crate::runs::constants::RUN_CHANGES_PER_TURN;
use crate::runs::models::{RunAuthority, RunChangeRequest};
use crate::store::errors::ControlError;
use crate::store::main::write::write;
use crate::store::models::ControlStore;

/// Apply `requests` in order, `RUN_CHANGES_PER_TURN` to a writer turn, a worker's consecutive node changes to one run in a fixed number of statements, so other writers go between turns; a batch of at most that many is one transaction, all or none, which the scheduler relies on to end a run together with its lost worker's nodes; each answer says whether its change was new, so a retried batch, including one a failure cut short after some turns, is stored once. Each change is stamped with its own, strictly later time than the one before, at the store's microsecond precision, so what is read back by time, such as `ctx.log` lines, keeps the worker's order. A failure links under `origin`, the address people reach the UI at.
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
            let mut start: usize = 0;
            while start < turn.len() {
                let run_id = turn[start].run_id;
                let batched = |request: &RunChangeRequest| {
                    request.run_id == run_id && batched_node_change(authority, request)
                };
                let end = if batched(&turn[start]) {
                    start
                        + turn[start..]
                            .iter()
                            .take_while(|request| batched(request))
                            .count()
                } else {
                    start + 1
                };
                let mut times = Vec::with_capacity(end - start);
                for _ in start..end {
                    if let Some(previous) = previous {
                        transaction.now = transaction
                            .now
                            .max(previous.trunc_subsecs(6) + TimeDelta::microseconds(1));
                    }
                    times.push(transaction.now);
                    previous = Some(transaction.now);
                }
                let changed;
                if batched(&turn[start]) {
                    (transaction, changed) = publish_node_changes(
                        transaction,
                        (authority, run_id),
                        (&turn[start..end], &times),
                    )
                    .await?;
                } else {
                    let new;
                    (transaction, new) =
                        change_run_in(transaction, (authority, &turn[start]), origin).await?;
                    changed = vec![new];
                }
                answers.extend(changed);
                start = end;
            }
            Ok((transaction, (answers, previous)))
        })
        .await?;
        applied.extend(answers);
    }
    Ok(applied)
}
