//! A command that selects from a past run starts from that run's settings, under the flags it gives itself.

use crate::argv::main::accepted_settings_arguments::accepted_settings_arguments;
use crate::argv::main::verb_position::verb_position;
use crate::run_selectors::main::inherited_settings::inherited_settings;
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
