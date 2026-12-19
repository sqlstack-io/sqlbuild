//! The kind of connection each of a target's sinks delivers through.

use std::collections::BTreeMap;

use pyo3::prelude::PyResult;
use sqlbuild_config::effective::constants::CONNECTION_KIND_KEY;

use crate::compile_driver::_helpers::model_sinks::SINK_CONNECTION_KEY;
use crate::compile_driver::_helpers::source_connections::target_connection_roles;
use crate::compile_driver::models::{ConnectionRoles, ProjectConfiguration, TargetSink};

/// The `kind` of the source connection each of `sinks`, `target`'s sinks, delivers through, by sink, for those naming one that sets it.
pub fn sink_connection_kinds(
    config: &ProjectConfiguration<'_, '_>,
    target: &str,
    sinks: &BTreeMap<String, TargetSink>,
) -> PyResult<BTreeMap<String, String>> {
    let roles: ConnectionRoles = target_connection_roles(config, Some(target))?;
    let mut kinds: BTreeMap<String, String> = BTreeMap::new();
    for (sink, TargetSink { settings, .. }) in sinks {
        let Some(name) = settings
            .get(SINK_CONNECTION_KEY)
            .and_then(toml::Value::as_str)
        else {
            continue;
        };
        for source in roles.sources.iter().filter(|source| source.name == name) {
            if let Some(kind) = source
                .settings
                .get(CONNECTION_KIND_KEY)
                .and_then(toml::Value::as_str)
            {
                kinds.insert(sink.clone(), kind.to_owned());
            }
        }
    }
    Ok(kinds)
}
