//! Which targets a sink delivers on, and the first that doesn't configure it.

use std::collections::BTreeMap;

use crate::errors::ConfigError;
use crate::model_sinks::constants::SINK_TARGETS_KEY;
use crate::model_sinks::models::SinkTarget;

/// Refuse a listed target the project doesn't configure or that switches the sink off, and a target the sink delivers on that doesn't configure it.
pub(crate) fn uncovered_target(
    model: &str,
    sink: &str,
    listed: Option<&[String]>,
    targets: &BTreeMap<String, SinkTarget>,
) -> Result<(), ConfigError> {
    if let Some(unknown) = listed
        .unwrap_or_default()
        .iter()
        .find(|target| !targets.contains_key(*target))
    {
        let known: Vec<&str> = targets.keys().map(String::as_str).collect();
        return Err(ConfigError::compile(format!(
            "model '{model}': sink '{sink}': {SINK_TARGETS_KEY} names unknown target \
             '{unknown}'; the project's targets are {}",
            known.join(", ")
        )));
    }
    if targets.is_empty() {
        return Err(ConfigError::compile(format!(
            "model '{model}' uses sink '{sink}', which no target configures; add \
             [targets.<target>.sinks.{sink}] to sqlbuild_project.toml"
        )));
    }
    for (target, SinkTarget { file, sinks }) in targets {
        let is_listed: bool = listed.is_some_and(|names| names.contains(target));
        if listed.is_some() && !is_listed {
            continue;
        }
        match sinks.get(sink) {
            Some((true, _)) => {}
            Some((false, decided)) if is_listed => {
                return Err(ConfigError::compile(format!(
                    "model '{model}' lists target {target} for sink '{sink}', but sink '{sink}' \
                     is disabled on {target} (enabled = false in {decided}); drop {target} from \
                     the sink's {SINK_TARGETS_KEY}, or configure it there"
                )));
            }
            Some((false, _)) => {}
            None => {
                let instead: String = match is_listed {
                    true => format!("drop {target} from the sink's {SINK_TARGETS_KEY}"),
                    false => "set enabled = false there".to_owned(),
                };
                return Err(ConfigError::compile(format!(
                    "model '{model}' uses sink '{sink}', which target {target} doesn't \
                     configure; add [targets.{target}.sinks.{sink}] to {file}, or {instead}"
                )));
            }
        }
    }
    Ok(())
}
