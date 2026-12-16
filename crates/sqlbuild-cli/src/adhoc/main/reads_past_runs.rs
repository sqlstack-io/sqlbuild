//! Which commands' selectors read past runs and select audits by name.

use crate::adhoc::constants::{INHERIT_DEST, PAST_RUN_ONLY_COMMANDS};
use crate::argv::main::command_takes_option::command_takes_option;

/// Whether `command`'s run selectors read past runs: every command that takes `--no-inherit`, so starts from the settings of a past run it selects from, and those that only check what they select.
#[must_use]
pub fn reads_past_runs(command: &str) -> bool {
    PAST_RUN_ONLY_COMMANDS.contains(&command) || command_takes_option(&[command], INHERIT_DEST)
}
