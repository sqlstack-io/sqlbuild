//! Derive a group's member waits from node lineage, refusing cycles and `wait_for` exclusions the lineage doesn't allow.

use std::collections::{BTreeMap, BTreeSet};

use crate::declarations::_helpers::group_waits::excluded_waits;
use crate::declarations::main::group_wait_graph::group_wait_graph;
use crate::declarations::models::GroupWaits;
use crate::store::errors::ControlError;

/// The members of `group` each member of `selections` waits for through `deps`, less those `exclusions` names, which it reads without waiting for.
pub fn group_waits(
    group: &str,
    (selections, deps): (
        &BTreeMap<String, BTreeSet<String>>,
        &BTreeMap<String, BTreeSet<String>>,
    ),
    exclusions: &BTreeMap<String, BTreeSet<String>>,
) -> Result<GroupWaits, ControlError> {
    let waits = group_wait_graph(selections, deps);
    if let Some(message) = waits.cycle_message(group) {
        return Err(ControlError::Invalid(message));
    }
    excluded_waits(group, waits.edges, exclusions)
}
