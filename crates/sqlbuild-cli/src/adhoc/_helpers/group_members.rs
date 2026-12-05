//! A build of one group, as `job:<group>` or `job:<group>,<narrowing>`, split into one build per member, as the group's run builds them.

use sqlbuild_orchestration::runs::types::GroupMemberCommands;

use crate::adhoc::_helpers::planner::{command_parts, selected_keys};
use crate::adhoc::_helpers::publication::IndexedPublication;
use crate::adhoc::constants::BUILD_VERB;

/// A command's verb, its selectors (`--select` and positional ones, which parsing also copies into `select`, once each) and its excludes, or why it is refused.
fn select_of(command: &[String]) -> Result<(String, Vec<String>, Vec<String>), String> {
    let (verb, mut selectors, _) = command_parts(command)?;
    let mut select: Vec<String> = selectors.remove("select").unwrap_or_default();
    for positional in selectors.remove("positional_select").unwrap_or_default() {
        if !select.contains(&positional) {
            select.push(positional);
        }
    }
    let exclude: Vec<String> = selectors.remove("exclude").unwrap_or_default();
    Ok((verb, select, exclude))
}

/// The group `command` builds alone and each member that selects a node, with the command naming it in the group's place; `None` for any other command.
pub(crate) fn group_member_commands(
    publication: &IndexedPublication,
    command: &[String],
) -> Result<Option<GroupMemberCommands>, String> {
    let (verb, select, exclude) = select_of(command)?;
    let [token] = select.as_slice() else {
        return Ok(None);
    };
    let (named, narrowing) = token
        .split_once(',')
        .map_or((token.as_str(), None), |(named, narrowing)| {
            (named, Some(narrowing))
        });
    let group = named.strip_prefix("job:").filter(|_| verb == BUILD_VERB);
    let Some((group, members)) =
        group.and_then(|group| Some((group, publication.jobs.groups.get(group)?)))
    else {
        return Ok(None);
    };
    let mut commands: Vec<(String, Vec<String>)> = Vec::new();
    for member in members {
        let alone = narrowing.map_or_else(
            || format!("job:{member}"),
            |narrowing| format!("job:{member},{narrowing}"),
        );
        let argv: Vec<String> = command
            .iter()
            .map(|argument| match argument.strip_suffix(token.as_str()) {
                Some("") => alone.clone(),
                Some(flag) if flag.ends_with('=') => format!("{flag}{alone}"),
                _ => argument.clone(),
            })
            .collect();
        let (_, rewritten, _) = select_of(&argv)?;
        if rewritten != [alone.clone()] {
            return Ok(None);
        }
        let selects = selected_keys(publication, &rewritten, &exclude, true)
            .map_or(true, |keys| !keys.is_empty());
        if selects {
            commands.push((member.clone(), argv));
        }
    }
    Ok(Some((group.to_owned(), commands)))
}
