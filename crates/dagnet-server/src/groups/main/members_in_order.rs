use crate::groups::models::{JobGroupDefinition, JobMember};
use std::collections::BTreeSet;
/// Members whose waits are all earlier come next, by name among equals; validation rejected cycles.
pub fn members_in_order<J>(group: &JobGroupDefinition<J>) -> Vec<JobMember> {
    let mut placed: BTreeSet<&str> = BTreeSet::new();
    let mut members: Vec<JobMember> = Vec::new();
    while members.len() < group.jobs.len() {
        let ready = ready_members(group, &placed);
        if ready.is_empty() {
            break;
        }
        for (name, waits) in ready {
            placed.insert(name);
            members.push(JobMember {
                job_key: name.clone(),
                waits_for: waits.clone(),
                reasons: group.wait_reasons.get(name).cloned().unwrap_or_default(),
                start_by: group.start_by.get(name).cloned(),
                not_before: group.not_before.get(name).cloned(),
                not_waited_for: group.not_waited_for.get(name).cloned().unwrap_or_default(),
            });
        }
    }
    members
}

/// Unplaced members whose every wait is already placed.
fn ready_members<'a, J>(
    group: &'a JobGroupDefinition<J>,
    placed: &BTreeSet<&str>,
) -> Vec<(&'a String, &'a BTreeSet<String>)> {
    group
        .jobs
        .iter()
        .filter(|(name, waits)| !placed.contains(name.as_str()) && all_placed(waits, placed))
        .collect()
}

fn all_placed(waits: &BTreeSet<String>, placed: &BTreeSet<&str>) -> bool {
    waits.iter().all(|wait| placed.contains(wait.as_str()))
}
