//! Why a model's `sinks` can't be used, or nothing.

use std::collections::{BTreeMap, BTreeSet};

use crate::errors::ConfigError;
use crate::model_sinks::_helpers::targets::uncovered_target;
use crate::model_sinks::constants::{MODEL_SINKS_KEY, REFRESH_ON_BUILD_KEY};
use crate::model_sinks::models::{ModelSinkEntry, SinkTarget};

/// The first problem with `model`'s sink `entries` on `targets`, each configured target's sinks; `dynamic` when it is a dynamic model a build doesn't refresh.
pub fn model_sinks_problem(
    model: &str,
    entries: Vec<ModelSinkEntry>,
    dynamic: bool,
    targets: &BTreeMap<String, SinkTarget>,
) -> Result<(), ConfigError> {
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for entry in entries {
        let ModelSinkEntry {
            sink,
            targets: listed,
            ..
        } = entry;
        if !seen.insert(sink.clone()) {
            return Err(ConfigError::compile(format!(
                "model '{model}': {MODEL_SINKS_KEY} lists sink '{sink}' twice"
            )));
        }
        if dynamic {
            return Err(ConfigError::compile(format!(
                "model '{model}' has sink '{sink}' but is a dynamic model the warehouse \
                 refreshes itself; set {REFRESH_ON_BUILD_KEY} true or remove the sink"
            )));
        }
        uncovered_target(model, &sink, listed.as_deref(), targets)?;
    }
    Ok(())
}
