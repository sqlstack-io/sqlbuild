//! A run as a reader sees it, with its `--vars` values withheld from one who may not read them.

use crate::runs::_helpers::lifecycle::withheld_vars::shown_command;
use crate::runs::models::RunRecord;

/// `run` as a reader sees it: its variables by name, with their values in them and in its command only when `values` is set.
pub(crate) fn shown_run(run: RunRecord, values: bool) -> RunRecord {
    let (command, settings, variables) = shown_command(run.command, run.settings, values);
    RunRecord {
        command,
        settings,
        variables,
        ..run
    }
}
