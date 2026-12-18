//! What each job group member waits for and feeds, from the group a snapshot publishes.

use std::collections::BTreeMap;

use crate::declarations::_helpers::group_waits::member_lineage;
use crate::declarations::_helpers::job_detail::members_in_order;
use crate::declarations::models::{GroupLineage, JobGroupDefinition, MemberLineage};
use crate::snapshots::models::SnapshotInput;

/// `group`'s members in run order, or `member` alone, each with its waits, the members it reaches through them and the members it feeds.
pub fn group_lineage(
    input: &SnapshotInput,
    group: &str,
    member: Option<&str>,
) -> Result<GroupLineage, String> {
    let groups: BTreeMap<String, JobGroupDefinition> = match input.documents.get("groups") {
        Some(document) => {
            serde_json::from_value(document.clone()).map_err(|error| error.to_string())?
        }
        None => BTreeMap::new(),
    };
    let Some(definition) = groups.get(group) else {
        return Err(format!("no job group named {group}"));
    };
    if let Some(member) = member
        && !definition.jobs.contains_key(member)
    {
        return Err(format!("{member} is not a member of job group {group}"));
    }
    let members: Vec<MemberLineage> = members_in_order(definition)
        .iter()
        .filter(|ordered| member.is_none_or(|name| name == ordered.job_key))
        .map(|ordered| member_lineage(input, definition, ordered))
        .collect();
    Ok(GroupLineage {
        group: group.to_owned(),
        members,
    })
}
