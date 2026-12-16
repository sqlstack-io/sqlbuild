//! Freeze job boundaries from snapshot lineage, rejecting cycles.

use std::collections::{BTreeMap, BTreeSet};

use crate::declarations::_helpers::group_waits::{excluded_waits, upstream_keys};
use crate::declarations::main::group_wait_graph::group_wait_graph;
use crate::declarations::models::{GroupWaits, JobDefinition};
use crate::snapshots::models::SnapshotInput;
use crate::store::errors::ControlError;

/// The members of `group` each member waits for by lineage, less those `exclusions` names, which it reads without waiting for.
pub fn group_dependencies(
    (group, input): (&str, &SnapshotInput),
    jobs: &BTreeMap<String, JobDefinition>,
    (members, exclusions): (&BTreeSet<String>, &BTreeMap<String, BTreeSet<String>>),
) -> Result<GroupWaits, ControlError> {
    if members.is_empty() || members.iter().any(|name| !jobs.contains_key(name)) {
        return Err(ControlError::Invalid("group needs known jobs".into()));
    }
    let selections: BTreeMap<String, BTreeSet<String>> = members
        .iter()
        .map(|name| (name.clone(), jobs[name].selection.clone()))
        .collect();
    let deps: BTreeMap<String, BTreeSet<String>> = input
        .nodes
        .keys()
        .map(|key| {
            let upstream: BTreeSet<String> = upstream_keys(input, key)
                .into_iter()
                .map(str::to_owned)
                .collect();
            (key.clone(), upstream)
        })
        .collect();
    let waits = group_wait_graph(&selections, &deps);
    if let Some(message) = waits.cycle_message(group) {
        return Err(ControlError::Invalid(message));
    }
    let (edges, not_waited_for) = excluded_waits(group, waits.edges.clone(), exclusions)?;
    Ok(GroupWaits {
        lineage: waits.edges,
        waits: edges,
        not_waited_for,
    })
}
