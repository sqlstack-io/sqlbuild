//! A command that selects from a past run starts from that run's settings, under the flags it gives itself.

use std::collections::BTreeMap;

use serde_json::Value as Json;
use sqlbuild_orchestration::runs::main::requests::window_settings::window_settings;
use sqlbuild_orchestration::runs::models::PastRunResults;

use crate::adhoc::constants::ALLOWED_DESTS;
use crate::argv::main::accepted_settings_arguments::accepted_settings_arguments;

/// `command` with the run-time settings of the past run it selects from as flags right after its verb: a flag the command gives comes later and wins, and `--vars` merges key by key; settings its verb doesn't take are left out.
pub fn inherited_command(command: &[String], run: &PastRunResults) -> Result<Vec<String>, String> {
    let Some((verb, flags)) = command.split_first() else {
        return Ok(Vec::new());
    };
    let run_time: BTreeMap<String, Json> = window_settings(&run.settings, run.window.as_ref())
        .into_iter()
        .filter(|(name, _)| ALLOWED_DESTS.contains(&name.as_str()))
        .collect();
    let mut inherited: Vec<String> = vec![verb.clone()];
    inherited.extend(accepted_settings_arguments(verb, &run_time)?);
    inherited.extend(flags.iter().cloned());
    Ok(inherited)
}
