//! A member of a group that runs the newest version starts on the newest published version that can still serve it, records on its group run each newer one it passed over, and records the inputs an earlier member built on an older version that have changed since.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::json;
use uuid::Uuid;

use crate::run_core::runs::_helpers::lifecycle::events::append_run_event;
use crate::run_core::runs::_helpers::lifecycle::queued::{
    record_stale_reads, reproject_queued_run,
};
use crate::run_core::runs::constants::BUILT_NODE_STATUSES;
use crate::run_core::runs::models::{SkippedVersion, StaleRead, VersionFit};
use crate::run_core::runs::types::{RunHost, RunRequestFields};
use dagnet_server::events::models::ControlEvent;
use dagnet_server::groups::models::VersionPolicy;
use dagnet_server::runs::constants::NODES_PER_STATEMENT;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use dagnet_store::store::types::Row;

/// The request `request` starts with: a member of a group whose version policy is `newest` moves to the newest published version, from the location's current snapshot down to its own, that can still serve it, and keeps the inputs it reads that are stale. On its group run it records each newer version it passed over and, when it starts on a newer version than the group, that it does. Every other run starts as queued.
pub(crate) async fn member_on_newest<H: RunHost>(
    transaction: ControlTransaction,
    request: &H::Request,
) -> Result<(ControlTransaction, H::Request), ControlError> {
    let Some(parent_id) = request.parent_run_id() else {
        return Ok((transaction, request.clone()));
    };
    let (transaction, rows) = query(
        transaction,
        "SELECT request_json FROM {prefix}runs WHERE run_id=$1",
        vec![Parameter::Id(parent_id)],
    )
    .await?;
    let parent: Option<H::Request> = rows
        .first()
        .map(|row| serde_json::from_value(row["request_json"].clone()))
        .transpose()
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    let Some(parent) = parent else {
        return Ok((transaction, request.clone()));
    };
    let (transaction, policy) = H::version_policy(transaction, &parent).await?;
    if policy != Some(VersionPolicy::Newest) {
        return Ok((transaction, request.clone()));
    }
    let (mut transaction, versions) = query(
        transaction,
        "SELECT s.snapshot_id, s.image_id, s.generation, o.generation AS own_generation, g.generation AS group_generation \
         FROM {prefix}current_snapshots c JOIN {prefix}snapshots n ON n.snapshot_id=c.snapshot_id \
         JOIN {prefix}snapshots o ON o.snapshot_id=$3 JOIN {prefix}snapshots g ON g.snapshot_id=$4 \
         JOIN {prefix}snapshots s ON s.location_id=c.location_id AND s.target=c.target \
         AND (s.snapshot_id=c.snapshot_id OR (s.generation>o.generation AND s.generation<n.generation)) \
         WHERE c.location_id=$1 AND c.target=$2 ORDER BY s.generation DESC",
        vec![
            Parameter::Id(request.location_id()),
            Parameter::Text(request.target().to_owned()),
            Parameter::Id(request.snapshot_id()),
            Parameter::Id(parent.snapshot_id()),
        ],
    )
    .await?;
    let mut skipped: Vec<SkippedVersion> = Vec::new();
    let mut moved: Option<(H::Request, i64)> = None;
    let mut cache = H::FitCache::default();
    for row in &versions {
        let generation: i64 = generation_of(row, "generation")?;
        let fit;
        (transaction, fit) =
            H::refit_member(transaction, (&parent, request), (row, &mut cache)).await?;
        match fit {
            VersionFit::Own => break,
            VersionFit::Serves(fitting) => {
                moved = Some((*fitting, generation));
                break;
            }
            VersionFit::Skipped(reason_code, message) => skipped.push(SkippedVersion {
                generation,
                reason_code: reason_code.into(),
                message,
                job_key: request.job_key().unwrap_or_default().to_owned(),
            }),
        }
    }
    let mut starting: H::Request = moved
        .as_ref()
        .map_or_else(|| request.clone(), |(fitting, _)| fitting.clone());
    let reads;
    (transaction, reads) = stale_reads::<H>(transaction, (parent_id, &starting)).await?;
    starting.set_stale_reads(reads);
    if moved.is_some() {
        let unclaimed;
        (transaction, unclaimed) = reproject_queued_run::<H>(transaction, &starting, None).await?;
        if !unclaimed {
            return Ok((transaction, request.clone()));
        }
    } else if !starting.stale_reads().is_empty() {
        transaction = record_stale_reads::<H>(transaction, &starting).await?;
    }
    let Some(first) = versions.first() else {
        return Ok((transaction, starting));
    };
    let own: i64 = generation_of(first, "own_generation")?;
    let generations = (
        moved.map_or(own, |(_, generation)| generation),
        generation_of(first, "group_generation")?,
    );
    let transaction =
        record_versions::<H>(transaction, (parent_id, &starting), (&skipped, generations)).await?;
    Ok((transaction, starting))
}

/// On group run `parent_id`, a warning for each version member `starting` passed over, with a platform event for alerts, and, when the member starts on a newer version than the group run, an info event saying so; `generations` are the member's and the group run's. The warning keeps the skip under `version` as servers before `job_key` read it, and alerts once per job and version in the group run, so a retry that passes over the same version again repeats none.
async fn record_versions<H: RunHost>(
    mut transaction: ControlTransaction,
    (parent_id, starting): (Uuid, &H::Request),
    (skipped, (generation, group_generation)): (&[SkippedVersion], (i64, i64)),
) -> Result<ControlTransaction, ControlError> {
    let job_key: String = starting.job_key().unwrap_or_default().to_owned();
    for skip in skipped {
        (transaction, _) = append_run_event::<H>(
            transaction,
            (
                parent_id,
                Uuid::new_v5(
                    &starting.run_id(),
                    format!("{}/{}", H::VERSION_SKIPPED_EVENT, skip.generation).as_bytes(),
                ),
            ),
            H::VERSION_SKIPPED_EVENT,
            json!({
                "resource_kind": "job",
                "resource_name": job_key,
                "version": {"job_key": job_key, "run_id": starting.run_id(), "skipped": {
                    "generation": skip.generation, "reason_code": skip.reason_code, "message": skip.message
                }}
            }),
        )
        .await?;
        let (event_type, payload) = H::version_skipped(starting, (parent_id, generation), skip);
        let event_id = Uuid::new_v5(
            &parent_id,
            format!("{event_type}/{job_key}/{}", skip.generation).as_bytes(),
        );
        let recorded;
        (transaction, recorded) = query(
            transaction,
            "SELECT 1 AS recorded FROM recall_events WHERE event_id=$1 LIMIT 1",
            vec![Parameter::Text(event_id.to_string())],
        )
        .await?;
        if !recorded.is_empty() {
            continue;
        }
        let occurred_at = transaction.now;
        let appended;
        (transaction, appended) = H::append_event(
            transaction,
            ControlEvent {
                event_id,
                invocation_id: format!("platform/{parent_id}"),
                event_type,
                producer: "platform",
                occurred_at,
                run_id: Some(parent_id),
                payload,
            },
        )
        .await?;
        if appended.conflicting {
            return Err(ControlError::Invalid(
                "a skipped version conflicts with a durable fact".into(),
            ));
        }
    }
    if generation > group_generation {
        (transaction, _) = append_run_event::<H>(
            transaction,
            (
                parent_id,
                Uuid::new_v5(&starting.run_id(), H::MEMBER_NEWER_VERSION_EVENT.as_bytes()),
            ),
            H::MEMBER_NEWER_VERSION_EVENT,
            json!({
                "resource_kind": "job",
                "resource_name": job_key,
                "version": {"job_key": job_key, "run_id": starting.run_id(), "generation": generation, "group_generation": group_generation}
            }),
        )
        .await?;
    }
    Ok(transaction)
}

fn generation_of(row: &Row, column: &str) -> Result<i64, ControlError> {
    row[column]
        .as_i64()
        .ok_or_else(|| ControlError::Invalid(format!("snapshot {column} is missing")))
}

/// The skipped versions of each of the group runs `groups`, by generation, each distinct skip once; a run whose members skipped none is absent.
pub(crate) async fn group_skipped_versions<H: RunHost>(
    mut transaction: ControlTransaction,
    groups: &[Uuid],
) -> Result<(ControlTransaction, BTreeMap<Uuid, Vec<SkippedVersion>>), ControlError> {
    let invocations: Vec<String> = groups
        .iter()
        .map(|run_id| format!("scheduler/{run_id}"))
        .collect();
    let mut skipped: BTreeMap<String, BTreeSet<SkippedVersion>> = BTreeMap::new();
    for chunk in invocations.chunks(NODES_PER_STATEMENT) {
        let rows;
        (transaction, rows) = query(
            transaction,
            &format!(
                "SELECT invocation_id, payload FROM recall_events WHERE event_type=$1 AND invocation_id IN ({})",
                Parameter::placeholders(2..=chunk.len() + 1)
            ),
            std::iter::once(Parameter::Text(H::VERSION_SKIPPED_EVENT.into()))
                .chain(chunk.iter().cloned().map(Parameter::Text))
                .collect(),
        )
        .await?;
        for row in rows {
            let payload: serde_json::Value = match &row["payload"] {
                serde_json::Value::String(text) => serde_json::from_str(text)
                    .map_err(|error| ControlError::Invalid(error.to_string()))?,
                other => other.clone(),
            };
            let invocation: String = row["invocation_id"].as_str().unwrap_or_default().to_owned();
            skipped
                .entry(invocation)
                .or_default()
                .insert(recorded_skip(&payload)?);
        }
    }
    let mut by_run: BTreeMap<Uuid, Vec<SkippedVersion>> = BTreeMap::new();
    for run_id in groups {
        if let Some(skips) = skipped.remove(&format!("scheduler/{run_id}")) {
            by_run.insert(*run_id, skips.into_iter().collect());
        }
    }
    Ok((transaction, by_run))
}

/// The skipped version a member's version-skipped event `payload` records, with the member that skipped it.
pub(crate) fn recorded_skip(payload: &serde_json::Value) -> Result<SkippedVersion, ControlError> {
    let mut skip: SkippedVersion = serde_json::from_value(payload["version"]["skipped"].clone())
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    payload["version"]["job_key"]
        .as_str()
        .unwrap_or_default()
        .clone_into(&mut skip.job_key);
    Ok(skip)
}

/// The inputs `request` reads, outside its own selection, that another member of group run `parent_id` built on an older version and whose content differs in the version `request` runs, by node key.
async fn stale_reads<H: RunHost>(
    transaction: ControlTransaction,
    (parent_id, request): (Uuid, &H::Request),
) -> Result<(ControlTransaction, Vec<StaleRead>), ControlError> {
    let (transaction, inputs) =
        H::node_inputs(transaction, request.snapshot_id(), request.selection()).await?;
    let inputs: BTreeSet<String> = inputs
        .into_iter()
        .filter(|key| !request.selection().contains(key))
        .collect();
    let (mut transaction, rows) = query(
        transaction,
        "SELECT generation FROM {prefix}snapshots WHERE snapshot_id=$1",
        vec![Parameter::Id(request.snapshot_id())],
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
                "SELECT n.node_key, r.run_id, s.generation FROM {{prefix}}run_nodes n JOIN {{prefix}}runs r ON r.run_id=n.run_id \
                 JOIN {{prefix}}snapshots s ON s.snapshot_id=r.snapshot_id WHERE r.parent_run_id=$1 AND r.run_id<>$2 \
                 AND n.kind='node' AND n.status IN ({BUILT_NODE_STATUSES}) AND n.node_key IN ({}) ORDER BY n.ended_at, r.run_id",
                Parameter::placeholders(3..=chunk.len() + 2)
            ),
            [Parameter::Id(parent_id), Parameter::Id(request.run_id())]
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
                "SELECT n.node_key, s.generation, n.node_hash FROM {{prefix}}snapshot_nodes n JOIN {{prefix}}snapshots s ON s.snapshot_id=n.snapshot_id \
                 WHERE s.location_id=$1 AND s.target=$2 AND s.generation BETWEEN $3 AND $4 AND n.node_key IN ({})",
                Parameter::placeholders(5..=chunk.len() + 4)
            ),
            [
                Parameter::Id(request.location_id()),
                Parameter::Text(request.target().to_owned()),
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
