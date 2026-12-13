//! The settings a command can't take alongside ones it already gives.

use std::collections::BTreeSet;

use crate::argv::_helpers::table::command_parser;

/// The destinations of every option of `command` that shares a mutually exclusive group with an option writing one of `given`, the given ones' own included; adding any of them to a command line giving `given` can be refused.
pub fn exclusive_dests(
    command: &str,
    given: &BTreeSet<String>,
) -> Result<BTreeSet<String>, String> {
    let actions = &command_parser(command)?.actions;
    let groups: BTreeSet<usize> = actions
        .iter()
        .filter(|action| {
            action
                .dest
                .as_ref()
                .is_some_and(|dest| given.contains(dest))
        })
        .filter_map(|action| action.mutex_group)
        .collect();
    Ok(actions
        .iter()
        .filter(|action| {
            action
                .mutex_group
                .is_some_and(|group| groups.contains(&group))
        })
        .filter_map(|action| action.dest.clone())
        .collect())
}
