//! `intended_roots`: the upstream skips that never fail a member's run.

use std::collections::BTreeSet;

use crate::run_core::group_outcomes::models::{HeldBackKind, UpstreamOutcome};

/// The roots of `upstream`'s skips that their members made on purpose, which never fail a run they hold nodes back in.
#[must_use]
pub fn intended_roots(upstream: &[UpstreamOutcome]) -> BTreeSet<String> {
    upstream
        .iter()
        .filter_map(|seed| seed.root.as_ref())
        .filter(|root| root.kind == HeldBackKind::Skipped)
        .map(|root| root.node_key.clone())
        .collect()
}
