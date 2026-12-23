//! The past runs `run:`, `failed:` and `skipped:` name, found by full ID or unique prefix in one location and target.

use std::collections::{BTreeMap, BTreeSet};

use uuid::Uuid;

use crate::declarations::main::definitions::frozen_definitions::frozen_definitions;
use crate::run_core::runs::constants::SUPERSEDED_CHILD;
use crate::run_core::runs::main::groups::load_group::load_group;
use crate::run_core::runs::main::groups::member_dependencies::member_dependencies;
use crate::run_core::runs::models::JobGroupContext;
use crate::run_core::runs::models::RunKind;
use crate::runs::constants::{
    AUDIT_KEY_PREFIX, CHECK_KIND, FAILED_RUN_NODE_STATUSES, MAX_LISTED_RUN_MATCHES,
    MIN_RUN_ID_PREFIX, NOT_RUN_STATUS, PAST_RUN_AUDIT_LIMIT,
};
use crate::runs::main::requests::place_member_audits::place_member_audits;
use crate::runs::main::requests::window_settings::window_settings;
use crate::runs::models::{
    PastRunResults, RunAuditFailure, RunWindow, SelectionProblem, SqlRunHost,
};
use crate::runs::types::PastRuns;
use crate::runs::types::PreparedPublication;
use crate::snapshots::main::reads::read_snapshot_nodes::read_snapshot_nodes;
use crate::snapshots::main::reads::snapshot_nodes::snapshot_nodes;
use crate::snapshots::types::SnapshotNodes;
use crate::warehouse_history::main::runs::read_ignored_audit_checks::read_ignored_audit_checks;
use crate::warehouse_history::main::runs::read_run_failure_recalls::read_run_failure_recalls;
use dagnet_server::groups::models::DependencyFailure;
use dagnet_server::groups::models::RunStatus;
use dagnet_server::runs::constants::{NODE_PENDING, NODE_RUNNING, SKIPPED_RUN_NODE_STATUS};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, ControlTransaction, Parameter, TransactionMode};
use dagnet_store::store::types::Row;

/// Each run `ids` names in `(location_id, target)`, or why one can't be read: too short, unknown or ambiguous.
pub(crate) async fn read_past_runs(
    mut transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
    ids: &BTreeSet<String>,
) -> Result<(ControlTransaction, Result<PastRuns, String>), ControlError> {
    let mut matched: BTreeMap<&String, Uuid> = BTreeMap::new();
    for id in ids {
        let found;
        (transaction, found) = matching_run(transaction, (location_id, target), id).await?;
        let run_id = match found {
            Ok(run_id) => run_id,
            Err(refusal) => return Ok((transaction, Err(refusal))),
        };
        matched.insert(id, run_id);
    }
    let runs: Vec<Uuid> = matched.values().copied().collect();
    let (mut transaction, recalls) =
        read_run_failure_recalls(transaction, (&runs, PAST_RUN_AUDIT_LIMIT)).await?;
    let mut past = PastRuns::new();
    for (id, run_id) in matched {
        let audits = recalls
            .get(&run_id)
            .map_or(&[][..], |recall| recall.audits.as_slice());
        let results;
        (transaction, results) = run_results(transaction, run_id, audits).await?;
        past.insert(id.clone(), results);
    }
    Ok((transaction, Ok(past)))
}

/// The past runs `select` and `exclude` name, read in their own transaction; a run that can't be read is a selection problem.
pub(crate) async fn read_selected_past_runs(
    store: &ControlStore,
    (location_id, target): (Uuid, &str),
    (prepared, select, exclude): (&dyn PreparedPublication, &str, &str),
) -> Result<Result<PastRuns, Box<SelectionProblem>>, ControlError> {
    let ids = prepared.run_selector_ids(&[select.to_owned(), exclude.to_owned()]);
    if ids.is_empty() {
        return Ok(Ok(PastRuns::new()));
    }
    let transaction = begin(store, TransactionMode::Read).await?;
    let (transaction, past) = read_past_runs(transaction, (location_id, target), &ids).await?;
    commit(transaction).await?;
    Ok(past.map_err(|message| {
        Box::new(SelectionProblem {
            code: None,
            message,
            help: None,
            location: None,
            suggestions: Vec::new(),
            refused: None,
        })
    }))
}

/// The one run whose ID is or starts with `id`, or why there isn't exactly one.
async fn matching_run(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
    id: &str,
) -> Result<(ControlTransaction, Result<Uuid, String>), ControlError> {
    let id_start = id.to_ascii_lowercase();
    if id_start.len() < MIN_RUN_ID_PREFIX {
        return Ok((
            transaction,
            Err(format!(
                "run ID '{id}' is too short: give the full ID or at least {MIN_RUN_ID_PREFIX} characters of it"
            )),
        ));
    }
    if !id_start
        .bytes()
        .all(|byte| byte.is_ascii_hexdigit() || byte == b'-')
    {
        return Ok((transaction, Err(format!("'{id}' is not a run ID"))));
    }
    let (transaction, rows) = query(
        transaction,
        &format!(
            "SELECT run_id FROM {{prefix}}runs WHERE location_id=$1 AND target=$2 \
             AND CAST(run_id AS TEXT) LIKE $3 ORDER BY run_id LIMIT {}",
            MAX_LISTED_RUN_MATCHES + 1
        ),
        vec![
            Parameter::Id(location_id),
            Parameter::Text(target.to_owned()),
            Parameter::Text(format!("{id_start}%")),
        ],
    )
    .await?;
    let matches: Vec<String> = rows
        .iter()
        .filter_map(|row| row["run_id"].as_str().map(str::to_owned))
        .collect();
    let refusal = match matches.as_slice() {
        [only] => {
            let run_id = Uuid::parse_str(only)
                .map_err(|error| ControlError::Schema(format!("stored run ID: {error}")))?;
            return Ok((transaction, Ok(run_id)));
        }
        [] => format!("no run '{id}' in this location and target"),
        many => {
            let shown: Vec<&str> = many
                .iter()
                .take(MAX_LISTED_RUN_MATCHES)
                .map(String::as_str)
                .collect();
            let more = if many.len() > MAX_LISTED_RUN_MATCHES {
                ", and more"
            } else {
                ""
            };
            format!(
                "run ID '{id}' is ambiguous: it starts {}{more}; give more of the ID",
                shown.join(", ")
            )
        }
    };
    Ok((transaction, Err(refusal)))
}

/// What one run selected, didn't finish and skipped, with its failed audits as `audit:<name>` and none it ignored, as Recall reads them (a group's include its members that were not run again, and its selection holds them too, since only its members record audit rows); for a run still under way, what had ended so far, a group's in its members because its own node rows stay pending until it ends, and as skipped also what its failures keep it from building. For a group run, a singular audit that failed attached to a node is left out of `failed`: its build built that model, which its error fails, so it reruns with the model rather than alone in a member. An audit its definition attaches stays failed, as in any run.
async fn run_results(
    transaction: ControlTransaction,
    run_id: Uuid,
    audits: &[RunAuditFailure],
) -> Result<(ControlTransaction, PastRunResults), ControlError> {
    let (transaction, runs) = query(
        transaction,
        "SELECT kind, status, snapshot_id, request_json FROM {prefix}runs WHERE run_id=$1",
        vec![Parameter::Id(run_id)],
    )
    .await?;
    let run = runs
        .first()
        .ok_or_else(|| ControlError::Schema(format!("run {run_id} is missing")))?;
    let status: RunStatus = serde_json::from_value(run["status"].clone())
        .map_err(|error| ControlError::Schema(format!("stored run status: {error}")))?;
    let snapshot_id: Uuid = serde_json::from_value(run["snapshot_id"].clone())
        .map_err(|error| ControlError::Schema(format!("stored snapshot ID: {error}")))?;
    let under_way_group =
        !status.is_terminal() && run["kind"].as_str() == Some(RunKind::JobGroup.as_str());
    let (transaction, rows) = query(
        transaction,
        "SELECT node_key, status, kind FROM {prefix}run_nodes WHERE run_id=$1",
        vec![Parameter::Id(run_id)],
    )
    .await?;
    let stored = &run["request_json"];
    let mut results = PastRunResults {
        run_id,
        settings: window_settings(
            &serde_json::from_value(stored["settings"].clone())
                .map_err(|error| ControlError::Schema(format!("stored run settings: {error}")))?,
            serde_json::from_value::<Option<RunWindow>>(stored["window"].clone())
                .map_err(|error| ControlError::Schema(format!("stored run window: {error}")))?
                .as_ref(),
        ),
        ..PastRunResults::default()
    };
    for (key, _) in counted(&rows) {
        results.selected.insert(key.to_owned());
    }
    let (transaction, group, outcomes) = if under_way_group {
        let (transaction, group) =
            load_group::<crate::runs::models::SqlRunHost>(transaction, run_id).await?;
        let (transaction, members) = query(
            transaction,
            &format!(
                "SELECT n.node_key, n.status, n.kind FROM {{prefix}}run_nodes n JOIN {{prefix}}runs r ON r.run_id=n.run_id \
                 WHERE r.parent_run_id=$1 AND NOT {SUPERSEDED_CHILD}"
            ),
            vec![Parameter::Id(run_id)],
        )
        .await?;
        (transaction, Some(group), members)
    } else {
        (transaction, None, rows)
    };
    let mut open = results.selected.clone();
    for (key, status) in counted(&outcomes) {
        if FAILED_RUN_NODE_STATUSES.contains(&status) {
            results.failed.insert(key.to_owned());
        } else if status == SKIPPED_RUN_NODE_STATUS {
            results.skipped.insert(key.to_owned());
        }
        if status != NODE_PENDING && status != NODE_RUNNING {
            open.remove(key);
        }
    }
    let transaction = if results
        .failed
        .iter()
        .any(|key| key.starts_with(AUDIT_KEY_PREFIX))
    {
        let (transaction, ignored) = read_ignored_audit_checks(transaction, run_id).await?;
        results.failed.retain(|key| !ignored.contains(key));
        transaction
    } else {
        transaction
    };
    let attached: BTreeSet<String> = audits
        .iter()
        .filter(|audit| audit.node_key.is_some())
        .map(|audit| format!("{AUDIT_KEY_PREFIX}{}", audit.name))
        .collect();
    results
        .failed
        .extend(audits.iter().map(|audit| format!("audit:{}", audit.name)));
    let transaction = if run["kind"].as_str() == Some(RunKind::JobGroup.as_str()) {
        let (transaction, audit_jobs) = member_audit_jobs(transaction, run_id).await?;
        let (transaction, nodes) = if attached.is_empty() {
            (transaction, BTreeMap::new())
        } else {
            read_snapshot_nodes(transaction, snapshot_id, &attached).await?
        };
        let inferred: BTreeSet<&String> = nodes
            .iter()
            .filter(|(_, node)| {
                node.definition
                    .get("target")
                    .is_none_or(serde_json::Value::is_null)
            })
            .map(|(key, _)| key)
            .collect();
        results
            .failed
            .retain(|key| audit_jobs.contains_key(key) || !inferred.contains(key));
        results.selected.extend(audit_jobs.keys().cloned());
        results.audit_jobs = audit_jobs;
        transaction
    } else {
        transaction
    };
    if !status.is_terminal() {
        let nodes = snapshot_nodes(&transaction.store, snapshot_id).await?;
        let blocked = blocked_nodes(&nodes, group.as_ref(), (&results.failed, &open));
        results.skipped.extend(blocked);
    }
    Ok((transaction, results))
}

/// The member jobs of the group run `run_id` whose current runs failed each singular audit, by `audit:<name>`; an attached audit fails its node, which a rerun selects.
async fn member_audit_jobs(
    transaction: ControlTransaction,
    run_id: Uuid,
) -> Result<(ControlTransaction, BTreeMap<String, BTreeSet<String>>), ControlError> {
    let (transaction, members) = query(
        transaction,
        &format!(
            "SELECT r.run_id, r.job_key FROM {{prefix}}runs r WHERE r.parent_run_id=$1 AND NOT {SUPERSEDED_CHILD}"
        ),
        vec![Parameter::Id(run_id)],
    )
    .await?;
    let mut jobs: BTreeMap<Uuid, String> = BTreeMap::new();
    for member in &members {
        let (Some(id), Some(job)) = (member["run_id"].as_str(), member["job_key"].as_str()) else {
            continue;
        };
        let id = Uuid::parse_str(id)
            .map_err(|error| ControlError::Schema(format!("stored run ID: {error}")))?;
        jobs.insert(id, job.to_owned());
    }
    let ids: Vec<Uuid> = jobs.keys().copied().collect();
    let (transaction, recalls) =
        read_run_failure_recalls(transaction, (&ids, PAST_RUN_AUDIT_LIMIT)).await?;
    let mut audit_jobs: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (member, recall) in recalls {
        let Some(job) = jobs.get(&member) else {
            continue;
        };
        for audit in recall
            .audits
            .into_iter()
            .filter(|audit| audit.node_key.is_none())
        {
            audit_jobs
                .entry(format!("{AUDIT_KEY_PREFIX}{}", audit.name))
                .or_default()
                .insert(job.clone());
        }
    }
    Ok((transaction, audit_jobs))
}

/// Each row's node key and status, leaving out audit checks not run because the target lacks a read: neither run nor failed.
fn counted(rows: &[Row]) -> impl Iterator<Item = (&str, &str)> {
    rows.iter().filter_map(|row| {
        let (Some(key), Some(status)) = (row["node_key"].as_str(), row["status"].as_str()) else {
            return None;
        };
        let unread = row["kind"].as_str() == Some(CHECK_KIND) && status == NOT_RUN_STATUS;
        (!unread).then_some((key, status))
    })
}

/// The `open` nodes a run still under way will not build because of what it `failed`, under its failure policy: those downstream of a failure; in a group, a member whose policy is `run` only those downstream of its own failures, a member whose policy is `skip` all of them once a member it depends on ended without success. A member already running when a sibling it doesn't wait for fails may still build some of these; the rerun then waits behind it and builds them again.
pub(crate) fn blocked_nodes(
    nodes: &SnapshotNodes,
    group: Option<&JobGroupContext<SqlRunHost>>,
    (failed, open): (&BTreeSet<String>, &BTreeSet<String>),
) -> BTreeSet<String> {
    let failures: BTreeSet<&str> = failed
        .iter()
        .map(String::as_str)
        .filter(|key| nodes.contains_key(*key))
        .collect();
    if failures.is_empty() {
        return BTreeSet::new();
    }
    let mut dependents: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (key, node) in nodes.iter() {
        for dependency in node
            .definition
            .get("deps")
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(serde_json::Value::as_str)
        {
            dependents.entry(dependency).or_default().push(key);
        }
    }
    let downstream = |from: &BTreeSet<&str>| -> BTreeSet<String> {
        let mut reached: BTreeSet<&str> = BTreeSet::new();
        let mut pending: Vec<&str> = from.iter().copied().collect();
        while let Some(key) = pending.pop() {
            for dependent in dependents.get(key).into_iter().flatten() {
                if reached.insert(dependent) {
                    pending.push(dependent);
                }
            }
        }
        reached
            .into_iter()
            .filter(|key| open.contains(*key))
            .map(str::to_owned)
            .collect()
    };
    let everywhere = downstream(&failures);
    let Some((group, declaration)) =
        group.and_then(|group| group.declaration().map(|declaration| (group, declaration)))
    else {
        return everywhere;
    };
    let mut blocked = everywhere.clone();
    for member in declaration.jobs.keys() {
        let policy = declaration.member_dependency_failure(member);
        if policy == DependencyFailure::Partial {
            continue;
        }
        let own: BTreeSet<&str> = group
            .definitions
            .jobs
            .get(member)
            .map(|job| job.selection.iter().map(String::as_str).collect())
            .unwrap_or_default();
        let dependencies = member_dependencies(group, member);
        let upstream_failed = group.members().any(|member| {
            dependencies.contains(member.job_key)
                && member.status.is_terminal()
                && !matches!(member.status, RunStatus::Success | RunStatus::Warn)
        });
        let kept: BTreeSet<String> = match policy {
            DependencyFailure::Skip if upstream_failed => own
                .iter()
                .filter(|key| open.contains(**key))
                .map(|key| (*key).to_owned())
                .collect(),
            DependencyFailure::Run => downstream(&failures.intersection(&own).copied().collect()),
            _ => continue,
        };
        blocked.retain(|key| !own.contains(key.as_str()));
        blocked.extend(kept.into_iter().filter(|key| own.contains(key.as_str())));
    }
    blocked
}

/// The singular audits `selection` holds that a past run the selectors name failed, each with the members of `group` that ran it there, as [`place_member_audits`] places them. Attached audits run with their nodes, as a job's do.
pub(crate) async fn rerun_member_audits(
    transaction: ControlTransaction,
    (snapshot_id, group): (Uuid, &str),
    (selection, past): (&BTreeSet<String>, &PastRuns),
) -> Result<
    (
        ControlTransaction,
        Result<BTreeMap<String, BTreeSet<String>>, String>,
    ),
    ControlError,
> {
    let audits: BTreeSet<String> = selection
        .iter()
        .filter(|key| key.starts_with(AUDIT_KEY_PREFIX))
        .cloned()
        .collect();
    if audits.is_empty() {
        return Ok((transaction, Ok(BTreeMap::new())));
    }
    let (transaction, nodes) = read_snapshot_nodes(transaction, snapshot_id, &audits).await?;
    let (transaction, mut definitions) = frozen_definitions(transaction, [snapshot_id]).await?;
    let members: Vec<String> = definitions
        .take(snapshot_id)?
        .groups
        .get(group)
        .map(|group| group.jobs.keys().cloned().collect())
        .unwrap_or_default();
    let singular = nodes.iter().filter(|(_, node)| {
        node.definition
            .get("target")
            .is_none_or(serde_json::Value::is_null)
    });
    let placed = place_member_audits(singular.map(|(audit, _)| audit), (group, &members), past);
    Ok((transaction, placed))
}
