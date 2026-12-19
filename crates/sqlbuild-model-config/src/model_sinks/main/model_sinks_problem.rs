//! Why a model's `sinks` can't be used, or nothing.

use std::collections::{BTreeMap, BTreeSet};

use crate::errors::ConfigError;
use crate::model_sinks::_helpers::entries::{entry_sink, listed_targets, shape_error};
use crate::model_sinks::_helpers::targets::uncovered_target;
use crate::model_sinks::constants::{MODEL_SINKS_KEY, REFRESH_ON_BUILD_KEY};
use crate::model_sinks::models::SinkTarget;
use crate::types::{AuthoredNode, NodeKind};

/// The first problem with `model`'s `sinks` on `targets`, each configured target's sinks; `dynamic` when it is a dynamic model a build doesn't refresh.
pub fn model_sinks_problem<N: AuthoredNode>(
    model: &str,
    sinks: &N,
    dynamic: bool,
    targets: &BTreeMap<String, SinkTarget>,
) -> Result<(), ConfigError> {
    if !matches!(sinks.kind(), NodeKind::List | NodeKind::Tuple) {
        return Err(shape_error(model));
    }
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for entry in sinks.items() {
        let (sink, listed) = entry_sink(model, &entry)?;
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
        let listed: Option<Vec<String>> = listed_targets(model, &sink, listed.as_ref())?;
        uncovered_target(model, &sink, listed.as_deref(), targets)?;
    }
    Ok(())
}
