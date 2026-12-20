//! Models of named job settings.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::job_settings::_helpers::frozen_selector::{frozen_function_excludes, frozen_sinks};
use crate::job_settings::constants::AUDIT_SELECTOR;
use crate::job_settings::types::PinnedJobs;

/// A frozen ad-hoc build's project directory and target, pinned jobs, the `job:` tokens naming them, their build-wide flags and the settings its command line gives.
#[derive(Clone, Debug)]
pub struct PinnedBuild {
    pub directory: (std::path::PathBuf, Option<String>),
    pub jobs: PinnedJobs,
    pub tokens: Vec<String>,
    pub flags: Vec<String>,
    pub given: BTreeSet<String>,
}

/// The selectors that select a frozen run's nodes back, and the functions it did not freeze.
#[derive(Clone, Debug)]
pub struct FrozenSelection {
    pub selectors: Vec<String>,
    pub exclude: Vec<String>,
}

impl FrozenSelection {
    /// The exclude selectors a build of the frozen `selection` takes, as a worker's build and a location's plan of it both do: one per sink of a frozen model the run left out, and one per function those nodes call that the run did not freeze, given each snapshot node's direct upstream keys. Which sinks the run named doesn't change them, since a named sink is one the run selected.
    #[must_use]
    pub fn excludes(
        selection: &BTreeSet<String>,
        upstream: &BTreeMap<String, Vec<String>>,
    ) -> Vec<String> {
        frozen_sinks(selection, &BTreeSet::new(), upstream)
            .1
            .into_iter()
            .chain(frozen_function_excludes(selection, upstream))
            .collect()
    }

    /// An ad-hoc run's `--select` per selector and pinned job token, then `--exclude` per function; a job's build selects only its frozen audits, which its `job:` selects but planning runs only when named.
    pub fn ad_hoc_flags(&self, ad_hoc: bool, pinned: Option<&PinnedBuild>) -> Vec<String> {
        if !ad_hoc {
            let audits = self
                .selectors
                .iter()
                .filter(|token| token.starts_with(AUDIT_SELECTOR));
            return audits
                .flat_map(|token| ["--select".to_owned(), token.clone()])
                .collect();
        }
        let tokens = pinned.into_iter().flat_map(|pinned| pinned.tokens.iter());
        let selected = self
            .selectors
            .iter()
            .chain(tokens)
            .map(|token| ("--select", token));
        let excluded = self.exclude.iter().map(|token| ("--exclude", token));
        selected
            .chain(excluded)
            .flat_map(|(flag, token)| [flag.to_owned(), token.clone()])
            .collect()
    }
}

/// A frozen run's settings, the command-line flags they become, and the job a job's build names.
#[derive(Debug)]
pub struct FrozenRunFlags {
    pub settings: BTreeMap<String, Value>,
    pub flags: Vec<String>,
    pub job_build: Option<String>,
}

/// A frozen job run's job, the selectors of its frozen nodes, the functions they call that it did not freeze, its settings, and the `(select, exclude)` its snapshot recorded as written, absent from older snapshots.
#[derive(Debug)]
pub struct FrozenJob {
    pub job: String,
    pub selectors: Vec<String>,
    pub exclude: Vec<String>,
    pub settings: BTreeMap<String, Value>,
    pub written: Option<(Vec<String>, Vec<String>)>,
}
