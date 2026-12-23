//! `standing_seeds`: the upstream seeds a member's build records, and where the skip each started.

use std::collections::BTreeSet;

use crate::run_core::group_outcomes::models::{SkipStarts, UpstreamNodeOutcome, UpstreamOutcome};

/// The `upstream` seeds outside `selected`, a kept one taken as not run when what it last produced no longer `stands`, with the root each kept one that stands names and the member job each seed's skip traces to.
pub fn standing_seeds<E>(
    upstream: &[UpstreamOutcome],
    selected: &BTreeSet<String>,
    mut stands: impl FnMut(&str) -> Result<bool, E>,
) -> Result<(Vec<UpstreamOutcome>, SkipStarts), E> {
    let mut seeds: Vec<UpstreamOutcome> = Vec::new();
    let mut starts: SkipStarts = SkipStarts::default();
    for seed in upstream
        .iter()
        .filter(|seed| !selected.contains(&seed.node_key))
    {
        let mut seed: UpstreamOutcome = seed.clone();
        if seed.outcome == UpstreamNodeOutcome::Kept && !stands(&seed.node_key)? {
            seed.outcome = UpstreamNodeOutcome::NotRun;
        } else if let (UpstreamNodeOutcome::Kept, Some(root)) = (seed.outcome, &seed.root) {
            starts.keep(&seed.node_key, &root.node_key);
        }
        seeds.push(seed);
    }
    starts.seeded(&seeds);
    Ok((seeds, starts))
}
