//! `effective_clone_concurrency`: how many relations one clone copies at once.

use crate::effective::constants::DEFAULT_CLONE_CONCURRENCY;
use crate::effective::models::{ConcurrencyLayers, EffectiveConcurrency};

/// `--concurrency` (where a job's `concurrency` arrives), else the target's, else `[settings]` when a config file sets it, else [`DEFAULT_CLONE_CONCURRENCY`].
#[must_use]
pub fn effective_clone_concurrency(
    layers: &ConcurrencyLayers,
    settings_set: bool,
) -> EffectiveConcurrency {
    EffectiveConcurrency {
        limit: layers
            .requested
            .or(layers.target)
            .or(settings_set.then_some(layers.settings))
            .unwrap_or(DEFAULT_CLONE_CONCURRENCY),
    }
}
