//! A command that selects from a past run starts from that run's settings, under the flags it gives itself.

use std::collections::BTreeMap;

use serde_json::Value as Json;
use sqlbuild_orchestration::runs::main::requests::window_settings::window_settings;

use crate::adhoc::constants::ALLOWED_DESTS;
use crate::argv::_helpers::table::root_parser;
use crate::argv::main::accepted_settings_arguments::accepted_settings_arguments;
use crate::argv::models::Nargs;
use crate::run_selectors::models::PastRunSettings;

/// `command` with the run-time settings of the past run it selects from as flags right after its verb: a flag the command gives comes later and wins, and `--vars` merges key by key; settings its verb doesn't take are left out. Options before the verb, such as `--project-dir`, stay where they are.
pub fn inherited_command(command: &[String], run: &PastRunSettings) -> Result<Vec<String>, String> {
    let Some(at) = verb_position(command) else {
        return Ok(command.to_vec());
    };
    let verb: &String = &command[at];
    let run_time: BTreeMap<String, Json> = window_settings(&run.settings, run.window.as_ref())
        .into_iter()
        .filter(|(name, _)| ALLOWED_DESTS.contains(&name.as_str()))
        .collect();
    let mut inherited: Vec<String> = command[..=at].to_vec();
    inherited.extend(accepted_settings_arguments(verb, &run_time)?);
    inherited.extend(command[at + 1..].iter().cloned());
    Ok(inherited)
}

/// Where the verb is in `command`: after the options `sqb` itself takes, and the value of each that takes one.
fn verb_position(command: &[String]) -> Option<usize> {
    let mut at: usize = 0;
    while let Some(token) = command.get(at) {
        if !token.starts_with('-') {
            return Some(at);
        }
        let (name, attached) = token
            .split_once('=')
            .map_or((token.as_str(), false), |(name, _)| (name, true));
        let action = root_parser()
            .actions
            .iter()
            .find(|action| action.option_strings.iter().any(|option| option == name))?;
        at += if attached || action.nargs != Nargs::Single {
            1
        } else {
            2
        };
    }
    None
}
