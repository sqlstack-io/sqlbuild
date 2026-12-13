//! A command that selects from a past run starts from that run's settings, under the flags it gives itself.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value as Json;
use sqlbuild_orchestration::runs::constants::WINDOW_CURSOR_SETTINGS;
use sqlbuild_orchestration::setting_sources::main::setting_sources::setting_sources;

use crate::adhoc::constants::ALLOWED_DESTS;
use crate::adhoc::main::recorded_settings::recorded_settings;
use crate::argv::_helpers::table::command_parser;
use crate::argv::main::command_settings_arguments::command_settings_arguments;
use crate::argv::main::exclusive_dests::exclusive_dests;
use crate::argv::main::given_setting_dests::given_setting_dests;
use crate::argv::main::verb_position::verb_position;
use crate::run_selectors::models::{InheritedCommand, PastRunSettings};

/// `command` with the run-time settings of the past run it selects from as flags right after its verb: a flag the command gives comes later and wins, and `--vars` merges key by key; settings its verb doesn't take, settings that can't go with a flag it gives, and every cursor setting when it gives a cursor flag are left out. Options before the verb, such as `--project-dir`, stay where they are. Its sources trace every setting it runs with, and each of the run's that a flag it gives replaced.
pub fn inherited_command(
    command: &[String],
    run: &PastRunSettings,
) -> Result<InheritedCommand, String> {
    let Some(at) = verb_position(command) else {
        return Ok(InheritedCommand {
            argv: command.to_vec(),
            sources: Vec::new(),
        });
    };
    let verb: &String = &command[at];
    let defined: BTreeSet<&str> = command_parser(verb)?
        .actions
        .iter()
        .filter_map(|action| action.dest.as_deref())
        .collect();
    let given: BTreeSet<String> = given_setting_dests(command).unwrap_or_default();
    let excluded: BTreeSet<String> = exclusive_dests(verb, &given)?;
    let cursor_given: bool = WINDOW_CURSOR_SETTINGS
        .iter()
        .any(|name| given.contains(*name));
    let cursor = |name: &str| cursor_given && WINDOW_CURSOR_SETTINGS.contains(&name);
    let offered: BTreeMap<String, Json> = run
        .settings
        .iter()
        .filter(|(name, _)| ALLOWED_DESTS.contains(&name.as_str()))
        .filter(|(name, _)| defined.contains(name.as_str()))
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect();
    let run_time: BTreeMap<String, Json> = offered
        .iter()
        .filter(|(name, _)| !excluded.contains(*name) && !cursor(name))
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect();
    let mut argv: Vec<String> = command[..=at].to_vec();
    argv.extend(command_settings_arguments(verb, &run_time)?);
    argv.extend(command[at + 1..].iter().cloned());
    let sources = match recorded_settings(&argv)? {
        Some(settings) => setting_sources((&run.run_id, &offered), &settings),
        None => Vec::new(),
    };
    Ok(InheritedCommand { argv, sources })
}
