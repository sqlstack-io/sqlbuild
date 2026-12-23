//! A member of a group that runs the newest version starts on the newest published version that can still serve it, records on its group run each newer one it passed over, and records the inputs an earlier member built on an older version that have changed since.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::json;
use sqlbuild_core::event_export::constants::{
    MEMBER_NEWER_VERSION_EVENT_TYPE, VERSION_SKIPPED_EVENT_TYPE,
};
use uuid::Uuid;

use crate::authorization::models::Action;
use crate::declarations::main::definitions::frozen_definitions::frozen_definitions;
use crate::declarations::models::Definitions;
use crate::declarations::types::JobGroupDefinition;
use crate::platform::types::PlatformEvent;
use crate::run_core::runs::_helpers::lifecycle::events::append_run_event;
use crate::run_core::runs::_helpers::lifecycle::queued::{
    record_stale_reads, reproject_queued_run,
};
use crate::run_core::runs::models::{RunKind, RunOrigin, SkippedVersion, StaleRead};
use crate::run_core::runs::types::SchedulerEvent;
use crate::runs::_helpers::requests::permissions::execution_scopes;
use crate::runs::constants::{
    AUDIT_KEY_PREFIX, BUILT_NODE_STATUSES, FULL_REFRESH_SETTING, PRINCIPAL_ACTOR_PREFIX,
};
use crate::runs::models::{RunCommand, RunRecord, RunRequest};
use crate::snapshots::main::reads::read_snapshot_nodes::read_snapshot_nodes;
use crate::snapshots::main::reads::snapshot_database_files::snapshot_database_files;
use crate::snapshots::main::write_sets::job_write_set::job_write_set;
use crate::snapshots::main::write_sets::needed_functions::needed_functions;
use crate::store_recall::main::append_control_event::append_control_event;
use dagnet_auth::access::main::decisions::decide_grant::decide_grant;
use dagnet_auth::access::main::decisions::person_role_rows::person_role_rows;
use dagnet_auth::access::models::GrantDecision;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::events::models::ControlEvent;
use dagnet_server::groups::models::VersionPolicy;
use dagnet_server::runs::constants::NODES_PER_STATEMENT;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use dagnet_store::store::types::Row;

/// The request `request` starts with: a member of a group whose version policy is `newest` moves to the newest published version, from the location's current snapshot down to its own, that can still serve it, and keeps the inputs it reads that are stale. On its group run it records each newer version it passed over and, when it starts on a newer version than the group, that it does. Every other run starts as queued.
pub(crate) async fn member_on_newest(
    transaction: ControlTransaction,
    request: &RunRequest,
) -> Result<(ControlTransaction, RunRequest), ControlError> {
    let Some(parent_id) = request.parent_run_id else {
        return Ok((transaction, request.clone()));
    };
    let (transaction, rows) = query(
        transaction,
        "SELECT request_json FROM {prefix}runs WHERE run_id=$1",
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
    let (mut transaction, versions) = query(
        transaction,
        "SELECT s.snapshot_id, s.image_id, s.generation, o.generation AS own_generation, g.generation AS group_generation \
         FROM {prefix}current_snapshots c JOIN {prefix}snapshots n ON n.snapshot_id=c.snapshot_id \
         JOIN {prefix}snapshots o ON o.snapshot_id=$3 JOIN {prefix}snapshots g ON g.snapshot_id=$4 \
         JOIN {prefix}snapshots s ON s.location_id=c.location_id AND s.target=c.target \
         AND (s.snapshot_id=c.snapshot_id OR (s.generation>o.generation AND s.generation<n.generation)) \
         WHERE c.location_id=$1 AND c.target=$2 ORDER BY s.generation DESC",
        vec![
            Parameter::Id(request.location_id),
            Parameter::Text(request.target.clone()),
            Parameter::Id(request.snapshot_id),
            Parameter::Id(parent.snapshot_id),
        ],
    )
    .await?;
    let mut skipped: Vec<SkippedVersion> = Vec::new();
    let mut moved: Option<(RunRequest, i64)> = None;
    let mut starter: Option<Starter> = None;
    for row in &versions {
        let generation: i64 = generation_of(row, "generation")?;
        let fit;
        (transaction, fit) =
            version_fit(transaction, (&parent, request), (row, &mut starter)).await?;
        match fit {
            Fit::Own => break,
            Fit::Serves(fitting) => {
                moved = Some((*fitting, generation));
                break;
            }
            Fit::Skipped(reason_code, message) => skipped.push(SkippedVersion {
                generation,
                reason_code: reason_code.into(),
                message,
                job_key: request.job_key.clone().unwrap_or_default(),
            }),
        }
    }
    let mut starting: RunRequest = moved
        .as_ref()
        .map_or_else(|| request.clone(), |(fitting, _)| fitting.clone());
    (transaction, starting.stale_reads) = stale_reads(transaction, (parent_id, &starting)).await?;
    if moved.is_some() {
        let unclaimed;
        (transaction, unclaimed) =
            reproject_queued_run::<crate::runs::models::SqlRunHost>(transaction, &starting, None)
                .await?;
        if !unclaimed {
            return Ok((transaction, request.clone()));
        }
    } else if !starting.stale_reads.is_empty() {
        transaction =
            record_stale_reads::<crate::runs::models::SqlRunHost>(transaction, &starting).await?;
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
        record_versions(transaction, (parent_id, &starting), (&skipped, generations)).await?;
    Ok((transaction, starting))
}

/// Whether a published version can serve a group member as it starts.
enum Fit {
    /// The version is the one the member already runs.
    Own,
    /// The member frozen again from the version.
    Serves(Box<RunRequest>),
    /// It can't, with a reason code and the reason as one plain sentence.
    Skipped(&'static str, String),
}

/// Whether the version in `row` can serve member `request` of group run `parent`: it must write the same local database file, since the member's claims hold the one it was queued on, still have the member's job in the group, and that job must still select every node the member was queued with, so the group still accounts for each; a failed audit the member reruns alone, which no job selects, needs only to be still published. A build finds the functions those nodes call again on the version, which may call others.
async fn version_fit(
    transaction: ControlTransaction,
    (parent, request): (&RunRequest, &RunRequest),
    (row, starter): (&Row, &mut Option<Starter>),
) -> Result<(ControlTransaction, Fit), ControlError> {
    let snapshot_id: Uuid = serde_json::from_value(row["snapshot_id"].clone())
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    let image_id: Option<String> = serde_json::from_value(row["image_id"].clone())
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    if snapshot_id == request.snapshot_id {
        return Ok((transaction, Fit::Own));
    }
    let (transaction, files) = snapshot_database_files(
        transaction,
        &BTreeSet::from([snapshot_id, request.snapshot_id]),
    )
    .await?;
    if files.get(&snapshot_id) != files.get(&request.snapshot_id) {
        return Ok((
            transaction,
            Fit::Skipped(
                "database_file_changed",
                "moves the target to another database file".into(),
            ),
        ));
    }
    let (transaction, mut frozen) = frozen_definitions(
        transaction,
        [snapshot_id, request.snapshot_id, parent.snapshot_id],
    )
    .await?;
    let mut readable: BTreeMap<Uuid, Definitions> = BTreeMap::new();
    for id in [snapshot_id, request.snapshot_id, parent.snapshot_id] {
        if readable.contains_key(&id) {
            continue;
        }
        match frozen.take(id) {
            Ok(definitions) => {
                readable.insert(id, definitions);
            }
            Err(ControlError::UnreadableSnapshot { .. }) => {}
            Err(error) => return Err(error),
        }
    }
    let group_key: &str = parent.job_key.as_deref().unwrap_or_default();
    let job_key: &str = request.job_key.as_deref().unwrap_or_default();
    let started_shape = readable
        .get(&parent.snapshot_id)
        .and_then(|definitions| definitions.groups.get(group_key))
        .map(|group| group.jobs.clone());
    let queued_job = readable
        .get(&request.snapshot_id)
        .and_then(|definitions| definitions.jobs.get(job_key))
        .map(|job| job.selection.clone());
    let Some(definitions) = readable.remove(&snapshot_id) else {
        return Ok((
            transaction,
            Fit::Skipped("unreadable", "can't be read".into()),
        ));
    };
    let Some(group) = definitions.groups.get(group_key) else {
        return Ok((
            transaction,
            Fit::Skipped(
                "group_removed",
                format!("removes the job group {group_key}"),
            ),
        ));
    };
    let Some(job) = definitions
        .jobs
        .get(job_key)
        .filter(|_| group.jobs.contains_key(job_key))
    else {
        return Ok((
            transaction,
            Fit::Skipped(
                "member_removed",
                format!("removes {job_key} from the group"),
            ),
        ));
    };
    if started_shape.is_some_and(|jobs| jobs != group.jobs) {
        return Ok((
            transaction,
            Fit::Skipped(
                "group_changed",
                "changes the job group's members or their order".into(),
            ),
        ));
    }
    let audits: BTreeSet<String> = request
        .selection
        .iter()
        .filter(|key| key.starts_with(AUDIT_KEY_PREFIX))
        .cloned()
        .collect();
    let (transaction, published) = read_snapshot_nodes(transaction, snapshot_id, &audits).await?;
    let missing: Vec<&String> = request
        .selection
        .iter()
        .filter(|key| !job.selection.contains(*key) && !published.contains_key(*key))
        .collect();
    if let Some(nodes) = nodes_text(&missing) {
        return Ok((
            transaction,
            Fit::Skipped(
                "selection_removed",
                format!("removes {nodes} from {job_key}"),
            ),
        ));
    }
    let queued_job: BTreeSet<String> = queued_job.unwrap_or_else(|| request.selection.clone());
    let resolved: BTreeSet<String> = request
        .selection
        .iter()
        .chain(job.selection.difference(&queued_job))
        .cloned()
        .collect();
    let (transaction, selection) = if request.command == RunCommand::Build {
        needed_functions(transaction, snapshot_id, (&resolved, &job.selection)).await?
    } else {
        (transaction, resolved)
    };
    let mut settings: BTreeMap<String, serde_json::Value> = job.settings.clone();
    if let Some(full_refresh) = request.settings.get(FULL_REFRESH_SETTING) {
        settings.insert(FULL_REFRESH_SETTING.into(), full_refresh.clone());
    }
    let (transaction, write_set) =
        job_write_set(transaction, snapshot_id, (&selection, &settings)).await?;
    let fitting = RunRequest {
        snapshot_id,
        image_id,
        selection,
        write_set,
        settings,
        ..request.clone()
    };
    authorized(transaction, (parent, starter), (fitting, job_key)).await
}

/// Whose access a member's newer version needs: no one's for a group run a schedule, a sensor or the system started, else the starting person's roles for the target, none when they are disabled or unknown.
enum Starter {
    System,
    Person(Option<Vec<Row>>),
}

/// `fitting` when whoever started group run `parent` may run it as it now is, with the nodes it now writes and whether it rewrites history; a group run a schedule or sensor started always may. Access is decided again, without auditing, as a launch of the member's job would decide it; the starter's roles are read once per member start, into `starter`.
async fn authorized(
    mut transaction: ControlTransaction,
    (parent, starter): (&RunRequest, &mut Option<Starter>),
    (fitting, job_key): (RunRequest, &str),
) -> Result<(ControlTransaction, Fit), ControlError> {
    if starter.is_none() {
        let principal: Option<&str> = parent
            .requested_by
            .strip_prefix(PRINCIPAL_ACTOR_PREFIX)
            .filter(|_| !matches!(parent.origin, RunOrigin::Schedule | RunOrigin::Sensor));
        *starter = Some(match principal.map(Uuid::parse_str) {
            Some(Ok(principal_id)) => {
                let rows;
                (transaction, rows) =
                    person_role_rows(transaction, principal_id, Some(fitting.target.clone()))
                        .await?;
                Starter::Person(rows)
            }
            Some(Err(_)) => Starter::Person(None),
            None => Starter::System,
        });
    }
    let refused: bool = match starter {
        Some(Starter::Person(Some(rows))) => {
            execution_scopes(&fitting, std::slice::from_ref(&fitting), Action::JobRun)
                .iter()
                .any(|(scope, _)| {
                    matches!(
                        decide_grant(rows, scope, DefaultRole::None),
                        GrantDecision::Denied(_)
                    )
                })
        }
        Some(Starter::Person(None)) => true,
        Some(Starter::System) | None => false,
    };
    if refused {
        return Ok((
            transaction,
            Fit::Skipped(
                "access_denied",
                format!(
                    "makes {job_key} need access the person who started the group doesn't have"
                ),
            ),
        ));
    }
    Ok((transaction, Fit::Serves(Box::new(fitting))))
}

/// Nodes as a message names them: one by name, or the first and how many more; none when there are none.
fn nodes_text(nodes: &[&String]) -> Option<String> {
    match nodes {
        [] => None,
        [one] => Some((*one).clone()),
        [first, rest @ ..] => Some(format!("{first} and {} more", rest.len())),
    }
}

/// On group run `parent_id`, a warning for each version member `starting` passed over, with a platform event for alerts, and, when the member starts on a newer version than the group run, an info event saying so; `generations` are the member's and the group run's. The warning keeps the skip under `version` as servers before `job_key` read it, and alerts once per job and version in the group run, so a retry that passes over the same version again repeats none.
async fn record_versions(
    mut transaction: ControlTransaction,
    (parent_id, starting): (Uuid, &RunRequest),
    (skipped, (generation, group_generation)): (&[SkippedVersion], (i64, i64)),
) -> Result<ControlTransaction, ControlError> {
    let job_key: String = starting.job_key.clone().unwrap_or_default();
    for skip in skipped {
        (transaction, _) = append_run_event::<crate::runs::models::SqlRunHost>(
            transaction,
            (
                parent_id,
                Uuid::new_v5(
                    &starting.run_id,
                    format!("{VERSION_SKIPPED_EVENT_TYPE}/{}", skip.generation).as_bytes(),
                ),
            ),
            VERSION_SKIPPED_EVENT_TYPE,
            json!({
                "resource_kind": "job",
                "resource_name": job_key,
                "version": {"job_key": job_key, "run_id": starting.run_id, "skipped": {
                    "generation": skip.generation, "reason_code": skip.reason_code, "message": skip.message
                }}
            }),
        )
        .await?;
        let platform = PlatformEvent::VersionSkipped {
            location_id: starting.location_id,
            target: starting.target.clone(),
            job_group_run_id: parent_id,
            run_id: starting.run_id,
            job_key: job_key.clone(),
            skipped_generation: skip.generation,
            started_generation: generation,
            reason_code: skip.reason_code.clone(),
            message: skip.message.clone(),
        };
        let event_id = Uuid::new_v5(
            &parent_id,
            format!("{}/{job_key}/{}", platform.event_type(), skip.generation).as_bytes(),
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
        (transaction, appended) = append_control_event(
            transaction,
            ControlEvent {
                event_id,
                invocation_id: format!("platform/{parent_id}"),
                event_type: platform.event_type(),
                producer: "platform",
                occurred_at,
                run_id: Some(parent_id),
                payload: json!({"platform": platform}),
            },
        )
        .await?;
        if appended.conflict.is_some() {
            return Err(ControlError::Invalid(
                "a skipped version conflicts with a durable fact".into(),
            ));
        }
    }
    if generation > group_generation {
        (transaction, _) = append_run_event::<crate::runs::models::SqlRunHost>(
            transaction,
            (
                parent_id,
                Uuid::new_v5(&starting.run_id, MEMBER_NEWER_VERSION_EVENT_TYPE.as_bytes()),
            ),
            MEMBER_NEWER_VERSION_EVENT_TYPE,
            json!({
                "resource_kind": "job",
                "resource_name": job_key,
                "version": {"job_key": job_key, "run_id": starting.run_id, "generation": generation, "group_generation": group_generation}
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

/// The version policy of group run `group`, as its group declares it in the snapshot the run pinned, or as an ad hoc group keeps it; none for every other run or when that snapshot can't be read.
async fn group_policy(
    transaction: ControlTransaction,
    group: &RunRequest,
) -> Result<(ControlTransaction, Option<VersionPolicy>), ControlError> {
    if let Some(adhoc) = &group.adhoc_group {
        return Ok((transaction, Some(adhoc.declaration.declared_policy())));
    }
    let Some(job_key) = group
        .job_key
        .as_ref()
        .filter(|_| group.kind == RunKind::JobGroup)
    else {
        return Ok((transaction, None));
    };
    let (transaction, mut frozen) = frozen_definitions(transaction, [group.snapshot_id]).await?;
    let definitions = frozen.take(group.snapshot_id);
    let Ok(definitions) = definitions else {
        return Ok((transaction, None));
    };
    let policy: Option<VersionPolicy> = definitions
        .groups
        .get(job_key)
        .map(JobGroupDefinition::declared_policy);
    Ok((transaction, policy))
}

/// Each listed group run's version policy, from the snapshots the listed groups pinned, read 100 snapshots per statement; an unreadable snapshot leaves its runs' policy unset.
pub(crate) async fn version_policies(
    transaction: ControlTransaction,
    runs: &mut [RunRecord],
) -> Result<ControlTransaction, ControlError> {
    let pinned: BTreeSet<Uuid> = runs
        .iter()
        .filter(|run| run.kind == RunKind::JobGroup)
        .map(|run| run.snapshot_id)
        .collect();
    let (transaction, mut frozen) = frozen_definitions(transaction, pinned.iter().copied()).await?;
    let mut known: BTreeMap<Uuid, Definitions> = BTreeMap::new();
    for snapshot_id in pinned {
        match frozen.take(snapshot_id) {
            Ok(definitions) => {
                known.insert(snapshot_id, definitions);
            }
            Err(ControlError::UnreadableSnapshot { .. }) => {}
            Err(error) => return Err(error),
        }
    }
    for run in runs.iter_mut().filter(|run| run.kind == RunKind::JobGroup) {
        run.version_policy = run
            .job_key
            .as_ref()
            .and_then(|job_key| known.get(&run.snapshot_id)?.groups.get(job_key))
            .map(JobGroupDefinition::declared_policy);
    }
    Ok(transaction)
}

/// Each listed group run's skipped versions, from the warnings its members recorded as they started, among the listing's `events`: by generation, each distinct skip once.
pub(crate) fn skipped_versions(
    runs: &mut [RunRecord],
    events: &[SchedulerEvent],
) -> Result<(), ControlError> {
    let mut skipped: BTreeMap<Uuid, BTreeSet<SkippedVersion>> = BTreeMap::new();
    for (_, run_id, payload) in events
        .iter()
        .filter(|(event_type, _, _)| event_type == VERSION_SKIPPED_EVENT_TYPE)
    {
        skipped
            .entry(*run_id)
            .or_default()
            .insert(recorded_skip(payload)?);
    }
    for run in runs.iter_mut().filter(|run| run.kind == RunKind::JobGroup) {
        run.skipped_versions = skipped
            .remove(&run.run_id)
            .map(|skips| skips.into_iter().collect())
            .unwrap_or_default();
    }
    Ok(())
}

/// The skipped versions of each of the group runs `groups`, by generation, each distinct skip once; a run whose members skipped none is absent.
pub(crate) async fn group_skipped_versions(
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
            std::iter::once(Parameter::Text(VERSION_SKIPPED_EVENT_TYPE.into()))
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
fn recorded_skip(payload: &serde_json::Value) -> Result<SkippedVersion, ControlError> {
    let mut skip: SkippedVersion = serde_json::from_value(payload["version"]["skipped"].clone())
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    payload["version"]["job_key"]
        .as_str()
        .unwrap_or_default()
        .clone_into(&mut skip.job_key);
    Ok(skip)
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
        "SELECT generation FROM {prefix}snapshots WHERE snapshot_id=$1",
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
                "SELECT n.node_key, r.run_id, s.generation FROM {{prefix}}run_nodes n JOIN {{prefix}}runs r ON r.run_id=n.run_id \
                 JOIN {{prefix}}snapshots s ON s.snapshot_id=r.snapshot_id WHERE r.parent_run_id=$1 AND r.run_id<>$2 \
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
                "SELECT n.node_key, s.generation, n.node_hash FROM {{prefix}}snapshot_nodes n JOIN {{prefix}}snapshots s ON s.snapshot_id=n.snapshot_id \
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
