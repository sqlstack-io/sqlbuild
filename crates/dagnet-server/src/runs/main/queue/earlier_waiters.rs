use crate::runs::models::{LimitWaiter, QueueCandidate};
use std::collections::BTreeSet;
/// Waiters ranked ahead of the candidate on a limit it takes, each with the first limit they share.
pub fn earlier_waiters<'a, R: crate::runs::types::AdmissionRequest>(
    waiters: &'a [LimitWaiter],
    candidate: &QueueCandidate<R>,
    limits: &'a BTreeSet<String>,
) -> Vec<(&'a LimitWaiter, &'a String)> {
    let position = candidate.rank();
    let mut earlier: Vec<(&LimitWaiter, &String)> = Vec::new();
    for waiter in waiters {
        if let Some(limit) = waiter.ahead_on(position, limits) {
            earlier.push((waiter, limit));
        }
    }
    earlier
}
