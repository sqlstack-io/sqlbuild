//! A member of a group that runs the newest version starts on the location's current snapshot, and records the inputs an earlier member built on an older version that have changed since.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};

use uuid::Uuid;

use crate::declarations::main::frozen_definitions::frozen_definitions;
use crate::declarations::models::{Definitions, GroupDefinition};
use crate::runs::_helpers::lifecycle::queued::{record_stale_reads, refreeze_queued_run};
use crate::runs::constants::{BUILT_NODE_STATUSES, FULL_REFRESH_SETTING, NODES_PER_STATEMENT};
use crate::runs::models::{RunKind, RunRecord, RunRequest, StaleRead, VersionPolicy};
use crate::snapshots::main::reads::read_snapshot_nodes::read_snapshot_nodes;
use crate::snapshots::main::write_sets::job_write_set::job_write_set;
use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::models::{ControlTransaction, Parameter};
use crate::store::types::Row;

/// The request `request` starts with: a member of a group whose version policy is `newest` moves to the location's current snapshot when that one still has its job in the group and selects some of its nodes, and keeps the inputs it reads that are stale; every other run starts as queued.
pub(crate) async fn member_on_newest(
    transaction: ControlTransaction,
    request: &RunRequest,
) -> Result<(ControlTransaction, RunRequest), ControlError> {
    let Some(parent_id) = request.parent_run_id else {
        return Ok((transaction, request.clone()));
    };
    let (transaction, rows) = query(
        transaction,
        "SELECT request_json FROM sqb_runs WHERE run_id=$1",
        vec![Parameter::Id(parent_id)],
    )
    .await?;
    let parent: Option<RunRequest> = rows
        .first()
        .map(|row| serde_json::from_value(row["request_json"].clone()))
        .transpose()
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    let Some(parent) = parent else {
        return Ok((transaction, request.clone()));
    };
    let (transaction, policy) = group_policy(transaction, &parent).await?;
    if policy != Some(VersionPolicy::Newest) {
        return Ok((transaction, request.clone()));
    }
    let (transaction, current) = query(
        transaction,
        "SELECT c.snapshot_id, s.image_id FROM sqb_current_snapshots c JOIN sqb_snapshots s ON s.snapshot_id=c.snapshot_id \
         WHERE c.location_id=$1 AND c.target=$2",
        vec![Parameter::Id(request.location_id), Parameter::Text(request.target.clone())],
    )
    .await?;
    let (mut transaction, moved) = match current.first() {
        Some(row) => newest_request(transaction, (&parent, request), row).await?,
        None => (transaction, None),
    };
    let mut starting: RunRequest = moved.clone().unwrap_or_else(|| request.clone());
    (transaction, starting.stale_reads) = stale_reads(transaction, (parent_id, &starting)).await?;
    if moved.is_some() {
        let (transaction, unclaimed) = refreeze_queued_run(transaction, &starting).await?;
        return Ok((
            transaction,
            if unclaimed { starting } else { request.clone() },
        ));
    }
    if starting.stale_reads.is_empty() {
        return Ok((transaction, starting));
    }
    Ok((record_stale_reads(transaction, &starting).await?, starting))
}

/// The member frozen again from the current snapshot in `row`, with the nodes it was queued with so the group still accounts for each, or none when it already runs that snapshot, its job is no longer one of the group's, or the job no longer selects every one of those nodes.
async fn newest_request(
    transaction: ControlTransaction,
    (parent, request): (&RunRequest, &RunRequest),
    row: &Row,
) -> Result<(ControlTransaction, Option<RunRequest>), ControlError> {
    let snapshot_id: Uuid = serde_json::from_value(row["snapshot_id"].clone())
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    let image_id: Option<String> = serde_json::from_value(row["image_id"].clone())
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    if snapshot_id == request.snapshot_id {
        return Ok((transaction, None));
    }
    let (transaction, definitions) = frozen_definitions(transaction, snapshot_id).await?;
    let Ok(definitions) = definitions else {
        return Ok((transaction, None));
    };
    let (Some(group_key), Some(job_key)) = (parent.job_key.as_ref(), request.job_key.as_ref())
    else {
        return Ok((transaction, None));
    };
    let member = definitions
        .groups
        .get(group_key)
        .is_some_and(|group| group.jobs.contains_key(job_key));
    let Some(job) = definitions.jobs.get(job_key).filter(|_| member) else {
        return Ok((transaction, None));
    };
    if !request.selection.is_subset(&job.selection) {
        return Ok((transaction, None));
    }
    let selection: BTreeSet<String> = request.selection.clone();
    let mut settings: BTreeMap<String, serde_json::Value> = job.settings.clone();
    if let Some(full_refresh) = request.settings.get(FULL_REFRESH_SETTING) {
        settings.insert(FULL_REFRESH_SETTING.into(), full_refresh.clone());
    }
    let (transaction, write_set) =
        job_write_set(transaction, snapshot_id, (&selection, &settings)).await?;
    Ok((
        transaction,
        Some(RunRequest {
            snapshot_id,
            image_id,
            selection,
            write_set,
            settings,
            ..request.clone()
        }),
    ))
}

/// The version policy of group run `group`, as its group declares it in the snapshot the run pinned; none for every other run or when that snapshot can't be read.
async fn group_policy(
    transaction: ControlTransaction,
    group: &RunRequest,
) -> Result<(ControlTransaction, Option<VersionPolicy>), ControlError> {
    let Some(job_key) = group
        .job_key
        .as_ref()
        .filter(|_| group.kind == RunKind::Group)
    else {
        return Ok((transaction, None));
    };
    let (transaction, definitions) = frozen_definitions(transaction, group.snapshot_id).await?;
    let Ok(definitions) = definitions else {
        return Ok((transaction, None));
    };
    let policy: Option<VersionPolicy> = definitions.groups.get(job_key).map(declared_policy);
    Ok((transaction, policy))
}

/// Each listed group run's version policy, read once per snapshot the listed groups pinned.
pub(crate) async fn version_policies(
    mut transaction: ControlTransaction,
    runs: &mut [RunRecord],
) -> Result<ControlTransaction, ControlError> {
    let mut known: BTreeMap<Uuid, Definitions> = BTreeMap::new();
    for run in runs.iter_mut().filter(|run| run.kind == RunKind::Group) {
        if let Entry::Vacant(entry) = known.entry(run.snapshot_id) {
            let definitions;
            (transaction, definitions) = frozen_definitions(transaction, run.snapshot_id).await?;
            let Ok(definitions) = definitions else {
                continue;
            };
            entry.insert(definitions);
        }
        run.version_policy = run
            .job_key
            .as_ref()
            .and_then(|job_key| known.get(&run.snapshot_id)?.groups.get(job_key))
            .map(declared_policy);
    }
    Ok(transaction)
}

/// What a group's `pin_version` declares.
fn declared_policy(group: &GroupDefinition) -> VersionPolicy {
    if group.pin_version {
        VersionPolicy::Pinned
    } else {
        VersionPolicy::Newest
    }
}

/// The inputs `request` reads, outside its own selection, that another member of group run `parent_id` built on an older version and whose content differs in the version `request` runs, by node key.
async fn stale_reads(
    transaction: ControlTransaction,
    (parent_id, request): (Uuid, &RunRequest),
) -> Result<(ControlTransaction, Vec<StaleRead>), ControlError> {
    let (transaction, nodes) =
        read_snapshot_nodes(transaction, request.snapshot_id, &request.selection).await?;
    let inputs: BTreeSet<String> = nodes
        .values()
        .filter_map(|node| node.definition.get("deps"))
        .filter_map(serde_json::Value::as_array)
        .flatten()
        .filter_map(serde_json::Value::as_str)
        .filter(|key| !request.selection.contains(*key))
        .map(str::to_owned)
        .collect();
    let (mut transaction, rows) = query(
        transaction,
        "SELECT generation FROM sqb_snapshots WHERE snapshot_id=$1",
        vec![Parameter::Id(request.snapshot_id)],
    )
    .await?;
    let Some(own) = rows.first().and_then(|row| row["generation"].as_i64()) else {
        return Ok((transaction, Vec::new()));
    };
    let mut builds: BTreeMap<String, (i64, Uuid)> = BTreeMap::new();
    let keys: Vec<&String> = inputs.iter().collect();
    for chunk in keys.chunks(NODES_PER_STATEMENT) {
        let rows;
        (transaction, rows) = query(
            transaction,
            &format!(
                "SELECT n.node_key, r.run_id, s.generation FROM sqb_run_nodes n JOIN sqb_runs r ON r.run_id=n.run_id \
                 JOIN sqb_snapshots s ON s.snapshot_id=r.snapshot_id WHERE r.parent_run_id=$1 AND r.run_id<>$2 \
                 AND n.kind='node' AND n.status IN ({BUILT_NODE_STATUSES}) AND n.node_key IN ({}) ORDER BY n.ended_at, r.run_id",
                Parameter::placeholders(3..=chunk.len() + 2)
            ),
            [Parameter::Id(parent_id), Parameter::Id(request.run_id)]
                .into_iter()
                .chain(chunk.iter().map(|key| Parameter::Text((*key).clone())))
                .collect(),
        )
        .await?;
        for row in rows {
            let key: Option<&str> = row["node_key"].as_str();
            let generation: Option<i64> = row["generation"].as_i64();
            let run_id: Uuid = serde_json::from_value(row["run_id"].clone())
                .map_err(|error| ControlError::Invalid(error.to_string()))?;
            if let (Some(key), Some(generation)) = (key, generation) {
                builds.insert(key.to_owned(), (generation, run_id));
            }
        }
    }
    builds.retain(|_, (generation, _)| *generation < own);
    let Some(oldest) = builds.values().map(|(generation, _)| *generation).min() else {
        return Ok((transaction, Vec::new()));
    };
    let mut hashes: BTreeMap<String, BTreeMap<i64, String>> = BTreeMap::new();
    let keys: Vec<&String> = builds.keys().collect();
    for chunk in keys.chunks(NODES_PER_STATEMENT) {
        let rows;
        (transaction, rows) = query(
            transaction,
            &format!(
                "SELECT n.node_key, s.generation, n.node_hash FROM sqb_snapshot_nodes n JOIN sqb_snapshots s ON s.snapshot_id=n.snapshot_id \
                 WHERE s.location_id=$1 AND s.target=$2 AND s.generation BETWEEN $3 AND $4 AND n.node_key IN ({})",
                Parameter::placeholders(5..=chunk.len() + 4)
            ),
            [
                Parameter::Id(request.location_id),
                Parameter::Text(request.target.clone()),
                Parameter::Integer(oldest),
                Parameter::Integer(own),
            ]
            .into_iter()
            .chain(chunk.iter().map(|key| Parameter::Text((*key).clone())))
            .collect(),
        )
        .await?;
        for row in rows {
            let key: Option<&str> = row["node_key"].as_str();
            let generation: Option<i64> = row["generation"].as_i64();
            let hash: Option<&str> = row["node_hash"].as_str();
            if let (Some(key), Some(generation), Some(hash)) = (key, generation, hash) {
                hashes
                    .entry(key.to_owned())
                    .or_default()
                    .insert(generation, hash.to_owned());
            }
        }
    }
    let mut reads: Vec<StaleRead> = Vec::new();
    for (node_key, (built_on, built_by)) in builds {
        let Some(versions) = hashes.get(&node_key) else {
            continue;
        };
        if let Some(changed_in) = first_change(versions, (built_on, own)) {
            reads.push(StaleRead {
                node_key,
                built_on_generation: built_on,
                changed_in_generation: changed_in,
                built_by_run_id: built_by,
            });
        }
    }
    Ok((transaction, reads))
}

/// The first version after `built_on`, up to `own`, whose node hash differs from the one it was built on; none when `own` has that hash again or the history is incomplete.
fn first_change(versions: &BTreeMap<i64, String>, (built_on, own): (i64, i64)) -> Option<i64> {
    let base: &String = versions.get(&built_on)?;
    if versions.get(&own) == Some(base) {
        return None;
    }
    versions
        .range(built_on + 1..=own)
        .find(|(_, hash)| *hash != base)
        .map(|(generation, _)| *generation)
}
