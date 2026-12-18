//! What each job group member waits for and feeds, from the group a snapshot publishes.

use std::collections::BTreeSet;

use crate::declarations::_helpers::documents::decode_definitions;
use crate::declarations::_helpers::group_waits::member_lineage;
use crate::declarations::_helpers::job_detail::members_in_order;
use crate::declarations::models::{GroupLineage, MemberLineage};
use crate::snapshots::models::SnapshotInput;

/// `group`'s members in run order, or `member` alone, each with its waits, the members it reaches through them and the members it feeds.
pub fn group_lineage(
    input: &SnapshotInput,
    group: &str,
    member: Option<&str>,
) -> Result<GroupLineage, String> {
    let definitions = decode_definitions(&input.documents)?;
    let Some(definition) = definitions.groups.get(group) else {
        return Err(format!("no job group named {group}"));
    };
    if let Some(member) = member
        && !definition.jobs.contains_key(member)
    {
        return Err(format!("{member} is not a member of job group {group}"));
    }
    let selected: BTreeSet<&str> = definition
        .jobs
        .keys()
        .filter_map(|name| definitions.jobs.get(name))
        .flat_map(|job| job.selection.iter().map(String::as_str))
        .collect();
    let members: Vec<MemberLineage> = members_in_order(definition)
        .iter()
        .filter(|ordered| member.is_none_or(|name| name == ordered.job_key))
        .map(|ordered| member_lineage((input, &selected), definition, ordered))
        .collect();
    Ok(GroupLineage {
        group: group.to_owned(),
        members,
    })
}
