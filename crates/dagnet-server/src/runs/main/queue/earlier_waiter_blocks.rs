use crate::runs::models::{LimitWaiter, QueueCandidate};
use std::collections::BTreeSet;
/// Strict per-limit queue order: an earlier waiter for any of the same limits goes first.
pub fn earlier_waiter_blocks<R: crate::runs::types::AdmissionRequest>(
    waiters: &[LimitWaiter],
    candidate: &QueueCandidate<R>,
    limits: &BTreeSet<String>,
) -> bool {
    let position = candidate.rank();
    waiters
        .iter()
        .any(|waiter| waiter.ahead_on(position, limits).is_some())
}
