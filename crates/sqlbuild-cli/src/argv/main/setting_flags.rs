//! The long flag that sets each setting a command takes.

use std::collections::BTreeMap;

use crate::argv::_helpers::table::command_parser;

/// Each setting `command` takes, by name, with the long flag that sets it rather than its `--no-` form.
pub fn setting_flags(command: &str) -> Result<BTreeMap<String, String>, String> {
    let mut flags: BTreeMap<String, String> = BTreeMap::new();
    for action in &command_parser(command)?.actions {
        let Some(dest) = &action.dest else {
            continue;
        };
        let long: Option<&String> = action
            .option_strings
            .iter()
            .find(|option| option.starts_with("--") && !option.starts_with("--no-"));
        if let Some(long) = long {
            flags.entry(dest.clone()).or_insert_with(|| long.clone());
        }
    }
    Ok(flags)
}
