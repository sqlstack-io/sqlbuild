//! The order a local build runs a job group's members in, one at a time.

use std::collections::{BTreeMap, BTreeSet};

use crate::declarations::models::JobGroupDefinition;

/// Each member after every member it waits for, ties by name, as a server run starts them when only one can run at a time.
#[must_use]
pub fn local_member_order(definition: &JobGroupDefinition) -> Vec<String> {
    let mut waiting: BTreeMap<&str, BTreeSet<&str>> = definition
        .jobs
        .iter()
        .map(|(member, waits)| (member.as_str(), waits.iter().map(String::as_str).collect()))
        .collect();
    let mut order: Vec<String> = Vec::with_capacity(waiting.len());
    while let Some(next) = waiting
        .iter()
        .find(|(_, waits)| waits.is_empty())
        .map(|(member, _)| *member)
    {
        waiting.remove(next);
        for waits in waiting.values_mut() {
            waits.remove(next);
        }
        order.push(next.to_owned());
    }
    order
}
