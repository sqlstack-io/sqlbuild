//! Rejection of unknown and removed keys in configuration mappings.

use crate::project::errors::ConfigFailure;
use crate::project::models::ConfigFile;
use crate::project::types::{Entries, Loaded};
use dagnet_discovery::models::ConfigValue;
use dagnet_project::rules::main::check_keys::check_keys;
use dagnet_project::rules::main::unsupported_keys_help::unsupported_keys_help;
use dagnet_project::rules::models::Problem;

/// Where a mapping lives: its file and the label messages name it by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Place<'a> {
    pub(crate) file: ConfigFile,
    pub(crate) label: &'a str,
}

fn sorted_unique<'a>(keys: impl IntoIterator<Item = &'a str>) -> Vec<&'a str> {
    let mut sorted: Vec<&str> = keys.into_iter().collect();
    sorted.sort_unstable();
    sorted.dedup();
    sorted
}

fn key_text(key: &ConfigValue) -> &str {
    match key {
        ConfigValue::String(text) => text,
        _ => "",
    }
}

fn unknown_keys<'a>(mapping: &'a Entries, allowed: &[&str]) -> Vec<&'a str> {
    sorted_unique(
        mapping
            .iter()
            .map(|(key, _)| key_text(key))
            .filter(|key| !allowed.contains(key)),
    )
}

/// `_validate_allowed_keys`: reject keys outside `allowed`, listing the allowed keys.
pub(crate) fn validate_allowed_keys(
    mapping: &Entries,
    allowed: &[&str],
    place: Place<'_>,
) -> Result<(), ConfigFailure> {
    check_keys(mapping, allowed, place.label).map_err(|problem| {
        let unknown: Vec<&str> = unknown_keys(mapping, allowed);
        problem_failure(place.file, problem).within(&unknown[..unknown.len().min(1)])
    })
}

/// A shared project rule's `problem` as a failure in `file`.
pub(crate) fn problem_failure(file: ConfigFile, problem: Problem) -> ConfigFailure {
    let failure = ConfigFailure::at(file, problem.message);
    match problem.help {
        Some(help) => failure.with_help(help),
        None => failure,
    }
}

/// `reject_unknown_mapping_keys`: the same check with the shared YAML-section wording.
pub(crate) fn reject_unknown_mapping_keys(
    mapping: &Entries,
    allowed: &[&str],
    place: Place<'_>,
) -> Loaded<()> {
    let unknown = unknown_keys(mapping, allowed);
    if unknown.is_empty() {
        return Ok(());
    }
    let listed = sorted_unique(allowed.iter().copied()).join(", ");
    Err(ConfigFailure::at(
        place.file,
        format!(
            "{} has unknown keys: {}; allowed keys: {listed}",
            place.label,
            unknown.join(", ")
        ),
    )
    .with_help(unsupported_keys_help(&unknown, allowed))
    .within(&unknown[..1]))
}
