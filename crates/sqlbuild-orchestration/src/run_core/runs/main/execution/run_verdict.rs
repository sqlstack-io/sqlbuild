//! One rule turns a run's node facts into its outcome, for the worker that reports it and the server that accepts it.

use std::collections::{BTreeMap, BTreeSet};

use crate::run_core::runs::models::NodeOutcome;
use dagnet_server::runs::models::RunOutcome;

/// A run's outcome and, when it failed, why: a skip fails it only when a failed sibling member caused it, never when its root is one of `intended`, the nodes an upstream member did not run on purpose.
#[must_use]
pub fn run_verdict(
    nodes: &BTreeMap<String, (NodeOutcome, Option<String>)>,
    intended: &BTreeSet<String>,
) -> (RunOutcome, Option<String>) {
    let named = |wanted: NodeOutcome, verb: &str| {
        let mut keys = nodes
            .iter()
            .filter(|(_, (outcome, _))| *outcome == wanted)
            .map(|(key, _)| key);
        let first = keys.next()?;
        Some(match keys.count() {
            0 => format!("{first} {verb}"),
            others => format!("{first} and {others} more {verb}"),
        })
    };
    let blocked = || {
        nodes
            .iter()
            .find_map(|(key, (outcome, cause))| match cause {
                Some(cause)
                    if *outcome == NodeOutcome::Skipped
                        && (cause == key || !nodes.contains_key(cause))
                        && !intended.contains(cause) =>
                {
                    Some(format!("{key} was blocked by {cause}, which failed"))
                }
                _ => None,
            })
    };
    let reason = named(NodeOutcome::Failed, "failed")
        .or_else(blocked)
        .or_else(|| named(NodeOutcome::Cancelled, "was cancelled"))
        .or_else(|| named(NodeOutcome::NotRun, "never ran"));
    match reason {
        Some(reason) => (RunOutcome::Failed, Some(reason)),
        None if nodes
            .values()
            .any(|(outcome, _)| *outcome == NodeOutcome::Warn) =>
        {
            (RunOutcome::Warn, None)
        }
        None => (RunOutcome::Success, None),
    }
}
