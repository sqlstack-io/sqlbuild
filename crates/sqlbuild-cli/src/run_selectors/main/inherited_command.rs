//! A command that selects from a past run starts from that run's settings, under the flags it gives itself.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value as Json;
use sqlbuild_orchestration::runs::constants::WINDOW_CURSOR_SETTINGS;

use crate::adhoc::constants::ALLOWED_DESTS;
use crate::argv::main::accepted_settings_arguments::accepted_settings_arguments;
use crate::argv::main::exclusive_dests::exclusive_dests;
use crate::argv::main::given_setting_dests::given_setting_dests;
use crate::argv::main::verb_position::verb_position;
use crate::run_selectors::models::PastRunSettings;

/// `command` with the run-time settings of the past run it selects from as flags right after its verb: a flag the command gives comes later and wins, and `--vars` merges key by key; settings its verb doesn't take, settings that can't go with a flag it gives, and every cursor setting when it gives a cursor flag are left out. Options before the verb, such as `--project-dir`, stay where they are.
pub fn inherited_command(command: &[String], run: &PastRunSettings) -> Result<Vec<String>, String> {
    let Some(at) = verb_position(command) else {
        return Ok(command.to_vec());
    };
    let verb: &String = &command[at];
    let mut inherited: Vec<String> = command[..=at].to_vec();
    inherited.extend(accepted_settings_arguments(
        verb,
        &inherited_settings(command, run)?,
    )?);
    inherited.extend(command[at + 1..].iter().cloned());
    Ok(inherited)
}

/// The settings of `run` that [`inherited_command`] puts before `command`'s own flags, by name; none for a command without a verb.
pub fn inherited_settings(
    command: &[String],
    run: &PastRunSettings,
) -> Result<BTreeMap<String, Json>, String> {
    let Some(at) = verb_position(command) else {
        return Ok(BTreeMap::new());
    };
    let given: BTreeSet<String> = given_setting_dests(command).unwrap_or_default();
    let excluded: BTreeSet<String> = exclusive_dests(&command[at], &given)?;
    let cursor_given: bool = WINDOW_CURSOR_SETTINGS
        .iter()
        .any(|name| given.contains(*name));
    let cursor = |name: &str| cursor_given && WINDOW_CURSOR_SETTINGS.contains(&name);
    Ok(run
        .settings
        .iter()
        .filter(|(name, _)| ALLOWED_DESTS.contains(&name.as_str()))
        .filter(|(name, _)| !excluded.contains(*name) && !cursor(name))
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect())
}
