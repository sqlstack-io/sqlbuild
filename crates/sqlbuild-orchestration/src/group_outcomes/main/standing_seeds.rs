//! `standing_seeds`: the upstream seeds a member's build records, and the root each kept seed names.

use std::collections::BTreeSet;

use crate::group_outcomes::models::{KeptRoots, UpstreamNodeOutcome, UpstreamOutcome};

/// The `upstream` seeds outside `selected`, a kept one taken as not run when what it last produced no longer `stands`, and the root each kept one that stands names.
pub fn standing_seeds<E>(
    upstream: &[UpstreamOutcome],
    selected: &BTreeSet<String>,
    mut stands: impl FnMut(&str) -> Result<bool, E>,
) -> Result<(Vec<UpstreamOutcome>, KeptRoots), E> {
    let mut seeds: Vec<UpstreamOutcome> = Vec::new();
    let mut kept_roots: KeptRoots = KeptRoots::default();
    for seed in upstream
        .iter()
        .filter(|seed| !selected.contains(&seed.node_key))
    {
        let mut seed: UpstreamOutcome = seed.clone();
        if seed.outcome == UpstreamNodeOutcome::Kept && !stands(&seed.node_key)? {
            seed.outcome = UpstreamNodeOutcome::NotRun;
        } else if let (UpstreamNodeOutcome::Kept, Some(root)) = (seed.outcome, &seed.root) {
            kept_roots.keep(&seed.node_key, &root.node_key);
        }
        seeds.push(seed);
    }
    Ok((seeds, kept_roots))
}
