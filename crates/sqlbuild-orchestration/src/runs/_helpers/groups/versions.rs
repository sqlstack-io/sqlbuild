//! A member of a group that runs the newest version starts on the newest published version that can still serve it, records on its group run each newer one it passed over, and records the inputs an earlier member built on an older version that have changed since.

use std::collections::{BTreeMap, BTreeSet};

use sqlbuild_core::event_export::constants::VERSION_SKIPPED_EVENT_TYPE;
use uuid::Uuid;

use crate::authorization::models::Action;
use crate::declarations::main::definitions::frozen_definitions::frozen_definitions;
use crate::declarations::models::Definitions;
use crate::declarations::types::JobGroupDefinition;
use crate::run_core::runs::main::groups::recorded_skip::recorded_skip;
use crate::run_core::runs::models::{RunKind, RunOrigin, SkippedVersion, VersionFit};
use crate::run_core::runs::types::SchedulerEvent;
use crate::runs::_helpers::requests::permissions::execution_scopes;
use crate::runs::constants::{AUDIT_KEY_PREFIX, FULL_REFRESH_SETTING, PRINCIPAL_ACTOR_PREFIX};
use crate::runs::models::{RunCommand, RunRecord, RunRequest};
use crate::snapshots::main::reads::read_snapshot_nodes::read_snapshot_nodes;
use crate::snapshots::main::reads::snapshot_database_files::snapshot_database_files;
use crate::snapshots::main::write_sets::job_write_set::job_write_set;
use crate::snapshots::main::write_sets::needed_functions::needed_functions;
use dagnet_auth::access::main::decisions::decide_grant::decide_grant;
use dagnet_auth::access::main::decisions::person_role_rows::person_role_rows;
use dagnet_auth::access::models::GrantDecision;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::groups::models::VersionPolicy;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;
use dagnet_store::store::types::Row;

/// Whether the version in `row` can serve member `request` of group run `parent`: it must write the same local database file, since the member's claims hold the one it was queued on, still have the member's job in the group, and that job must still select every node the member was queued with, so the group still accounts for each; a failed audit the member reruns alone, which no job selects, needs only to be still published. A build finds the functions those nodes call again on the version, which may call others.
pub(crate) async fn version_fit(
    transaction: ControlTransaction,
    (parent, request): (&RunRequest, &RunRequest),
    (row, starter): (&Row, &mut Option<Starter>),
) -> Result<(ControlTransaction, VersionFit<RunRequest>), ControlError> {
    let snapshot_id: Uuid = serde_json::from_value(row["snapshot_id"].clone())
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    let image_id: Option<String> = serde_json::from_value(row["image_id"].clone())
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    if snapshot_id == request.snapshot_id {
        return Ok((transaction, VersionFit::Own));
    }
    let (transaction, files) = snapshot_database_files(
        transaction,
        &BTreeSet::from([snapshot_id, request.snapshot_id]),
    )
    .await?;
    if files.get(&snapshot_id) != files.get(&request.snapshot_id) {
        return Ok((
            transaction,
            VersionFit::Skipped(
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
            VersionFit::Skipped("unreadable", "can't be read".into()),
        ));
    };
    let Some(group) = definitions.groups.get(group_key) else {
        return Ok((
            transaction,
            VersionFit::Skipped(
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
            VersionFit::Skipped(
                "member_removed",
                format!("removes {job_key} from the group"),
            ),
        ));
    };
    if started_shape.is_some_and(|jobs| jobs != group.jobs) {
        return Ok((
            transaction,
            VersionFit::Skipped(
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
            VersionFit::Skipped(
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
pub(crate) enum Starter {
    System,
    Person(Option<Vec<Row>>),
}

/// `fitting` when whoever started group run `parent` may run it as it now is, with the nodes it now writes and whether it rewrites history; a group run a schedule or sensor started always may. Access is decided again, without auditing, as a launch of the member's job would decide it; the starter's roles are read once per member start, into `starter`.
async fn authorized(
    mut transaction: ControlTransaction,
    (parent, starter): (&RunRequest, &mut Option<Starter>),
    (fitting, job_key): (RunRequest, &str),
) -> Result<(ControlTransaction, VersionFit<RunRequest>), ControlError> {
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
            VersionFit::Skipped(
                "access_denied",
                format!(
                    "makes {job_key} need access the person who started the group doesn't have"
                ),
            ),
        ));
    }
    Ok((transaction, VersionFit::Serves(Box::new(fitting))))
}

/// Nodes as a message names them: one by name, or the first and how many more; none when there are none.
fn nodes_text(nodes: &[&String]) -> Option<String> {
    match nodes {
        [] => None,
        [one] => Some((*one).clone()),
        [first, rest @ ..] => Some(format!("{first} and {} more", rest.len())),
    }
}

/// The version policy of group run `group`, as its group declares it in the snapshot the run pinned, or as an ad hoc group keeps it; none for every other run or when that snapshot can't be read.
pub(crate) async fn group_policy(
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
