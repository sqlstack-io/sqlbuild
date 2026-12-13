//! The settings one command defines, against the same table as the command-line parser.

use std::collections::BTreeSet;

use crate::argv::_helpers::table::command_parser;

/// The destination of every option `command` takes, such as `full_refresh`.
pub fn command_dests(command: &str) -> Result<BTreeSet<&'static str>, String> {
    Ok(command_parser(command)?
        .actions
        .iter()
        .filter_map(|action| action.dest.as_deref())
        .collect())
}
