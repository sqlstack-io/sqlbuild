//! The entries of a model's `sinks`, each read as SQLBuild reads it.

use crate::errors::ConfigError;
use crate::model_sinks::_helpers::entries::{shape_error, sink_entry};
use crate::model_sinks::models::ModelSinkEntry;
use crate::types::{AuthoredNode, NodeKind};

/// Each entry of `model`'s `sinks`, in header order; a malformed list or entry is refused.
pub fn model_sink_entries<N: AuthoredNode>(
    model: &str,
    sinks: &N,
) -> Result<Vec<ModelSinkEntry>, ConfigError> {
    if !matches!(sinks.kind(), NodeKind::List | NodeKind::Tuple) {
        return Err(shape_error(model));
    }
    sinks
        .items()
        .iter()
        .map(|entry| sink_entry(model, entry))
        .collect()
}
