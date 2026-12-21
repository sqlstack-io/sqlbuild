//! Decode the same immutable declaration documents at publication and execution boundaries, and check what a location publishes.

use std::collections::BTreeMap;
use std::num::NonZeroU32;

use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::declarations::models::{Definitions, JobDefinition, PublishedDeclarations};
use crate::declarations::types::JobGroupDefinition;
use crate::snapshots::constants::DECLARATIONS_DOCUMENT;
use crate::snapshots::models::SnapshotInput;
use dagnet_store::store::errors::ControlError;

fn document<T: DeserializeOwned>(
    documents: &BTreeMap<String, Value>,
    name: &str,
) -> Result<BTreeMap<String, T>, String> {
    documents.get(name).map_or_else(
        || Ok(BTreeMap::new()),
        |value| serde_json::from_value(value.clone()).map_err(|error| format!("{name}: {error}")),
    )
}

/// The declarations document in `documents`; empty for a snapshot published without one.
pub(crate) fn decode_declarations(
    documents: &BTreeMap<String, Value>,
) -> Result<PublishedDeclarations, ControlError> {
    documents.get(DECLARATIONS_DOCUMENT).map_or_else(
        || Ok(PublishedDeclarations::default()),
        |value| {
            serde_json::from_value(value.clone()).map_err(|error| {
                ControlError::Invalid(format!("{DECLARATIONS_DOCUMENT} document: {error}"))
            })
        },
    )
}

/// The declarations in `documents`, or why one of them does not decode.
pub(crate) fn decode_definitions(
    documents: &BTreeMap<String, Value>,
) -> Result<Definitions, String> {
    let mut definitions = Definitions {
        jobs: document(documents, "jobs")?,
        groups: document(documents, "groups")?,
        roles: documents.get("roles").cloned(),
        ..Definitions::default()
    };
    for (name, value) in document::<Value>(documents, "triggers")? {
        if value.get("function").is_some() {
            definitions.sensors.insert(
                name,
                serde_json::from_value(value).map_err(|error| format!("triggers: {error}"))?,
            );
        } else {
            definitions.triggers.insert(
                name,
                serde_json::from_value(value).map_err(|error| format!("triggers: {error}"))?,
            );
        }
    }
    Ok(definitions)
}

/// Every declaration limits each of its groups alike, every wait reason names known nodes, and every `start_by`, `not_before` and exclusion can be honoured.
pub(crate) fn limits_and_reasons(
    definitions: &Definitions,
    input: &SnapshotInput,
) -> Result<(), ControlError> {
    let mut limits: BTreeMap<String, NonZeroU32> = BTreeMap::new();
    for (name, job) in &definitions.jobs {
        limits = same_limits(name, job, limits)?;
    }
    for (name, group) in &definitions.groups {
        limits = same_limits(name, &group.job, limits)?;
        if !known_reasons(group, input) {
            return Err(ControlError::Invalid(format!(
                "group {name} has wait reasons outside its members' waits or the snapshot"
            )));
        }
        if let Some(member) = group.unusable_start_by() {
            return Err(ControlError::Invalid(format!(
                "group {name}: start_by of {member} needs on_failure = \"run\" and a time of day as HH:MM in an IANA time zone"
            )));
        }
        if let Some(member) = group.unusable_not_before() {
            return Err(ControlError::Invalid(format!(
                "group {name}: not_before of {member} needs a time of day as HH:MM in an IANA time zone"
            )));
        }
        if let Some(member) = group.unusable_exclusion() {
            return Err(ControlError::Invalid(format!(
                "group {name}: wait_for exclude of {member} names itself, a job it waits for, or a job outside the group"
            )));
        }
    }
    Ok(())
}

/// `limits` with the declaration's own: no amount above its pool's limit, and one limit per pool.
fn same_limits(
    name: &str,
    job: &JobDefinition,
    mut limits: BTreeMap<String, NonZeroU32>,
) -> Result<BTreeMap<String, NonZeroU32>, ControlError> {
    for (pool, slots) in &job.pools {
        if slots.amount > slots.limit {
            return Err(ControlError::Invalid(format!(
                "{name} takes more slots of pool {pool} than its limit"
            )));
        }
        if *limits.entry(pool.clone()).or_insert(slots.limit) != slots.limit {
            return Err(ControlError::Invalid(format!(
                "pool {pool} has more than one limit"
            )));
        }
    }
    Ok(limits)
}

/// Wait reasons are shown, never scheduled by: each names a wait of its member and two snapshot nodes.
fn known_reasons(group: &JobGroupDefinition, input: &SnapshotInput) -> bool {
    for (member, reasons) in &group.wait_reasons {
        let Some(waits) = group.jobs.get(member) else {
            return false;
        };
        for reason in reasons {
            let excluded = group
                .not_waited_for
                .get(member)
                .is_some_and(|excluded| excluded.contains(&reason.upstream_job));
            if !(waits.contains(&reason.upstream_job) || excluded)
                || !input.nodes.contains_key(&reason.from_node)
                || !input.nodes.contains_key(&reason.to_node)
            {
                return false;
            }
        }
    }
    true
}
