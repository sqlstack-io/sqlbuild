//! Failed nodes block only their lineage dependents inside a group, unless the member's policy says otherwise.

use crate::run_core::runs::models::JobGroupContext;
use crate::run_core::runs::types::{RunHost, RunRequestFields};
use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::run_core::group_outcomes::models::{EndedNode, NotWaitedFor, UpstreamOutcome};
use crate::run_core::runs::_helpers::groups::context::{held_group, load_group};
use crate::run_core::runs::_helpers::groups::decisions::upstream_seeds;
use dagnet_server::groups::models::DependencyFailure;
use dagnet_server::groups::models::{JobGroupMember, QueueWait, RunStatus};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::decode_row::decode_row;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use dagnet_store::store::types::Row;

/// `groups`, holding `request`'s group when it has one, and whether nothing holds `request` back, its group read once into `groups`, so a claim reads each group once however many of its members it passes over. A caller that changes a member's status in the same transaction drops its read of that member's group first.
pub(crate) async fn child_ready<H: RunHost>(
    transaction: ControlTransaction,
    request: &H::Request,
    groups: BTreeMap<Uuid, JobGroupContext<H>>,
    file: Option<&str>,
) -> Result<
    (
        ControlTransaction,
        (BTreeMap<Uuid, JobGroupContext<H>>, bool),
    ),
    ControlError,
> {
    let Some(parent_id) = request.parent_run_id() else {
        return Ok((transaction, (groups, true)));
    };
    let now = transaction.now;
    let (transaction, groups) = held_group::<H>(transaction, parent_id, groups).await?;
    let group = &groups[&parent_id];
    let waits = group_child_waits(group, request, now)?;
    let file_busy = file.is_some()
        && group.parent.request_json.snapshot_id() == request.snapshot_id()
        && group
            .children
            .iter()
            .any(|child| child.state.worker_instance.is_some());
    Ok((transaction, (groups, waits.is_empty() && !file_busy)))
}

/// What holds `request`, a child of `group`, back at `now`, from the group already loaded: past its `start_by` deadline, only the group not running; before its `not_before` time, that time too.
pub(crate) fn group_child_waits<H: RunHost>(
    group: &JobGroupContext<H>,
    request: &H::Request,
    now: DateTime<Utc>,
) -> Result<Vec<QueueWait>, ControlError> {
    let parent_id = group.parent.request_json.run_id();
    let name = request
        .job_key()
        .ok_or_else(|| ControlError::Invalid("group child has no job".into()))?;
    let declaration = group
        .declaration()
        .ok_or_else(|| ControlError::Invalid("group has no declaration".into()))?;
    declaration.child_waits(
        (
            parent_id,
            group.parent.state.status == RunStatus::Running
                && group.parent.state.cancel_requested_at.is_none(),
        ),
        group.members(),
        (name, started_for(group, request), now),
    )
}
fn started_for<H: RunHost>(
    group: &JobGroupContext<H>,
    request: &H::Request,
) -> Option<DateTime<Utc>> {
    group
        .started_for
        .filter(|_| !group.started_by_person.contains(&request.run_id()))
}
/// Whether the deadline of `request`, member `name` of `group`'s run, has passed at `now`, so it no longer waits for the members it runs after; never in a run or a member retry a person started.
pub(crate) fn past_start_by<H: RunHost>(
    group: &JobGroupContext<H>,
    (request, name): (&H::Request, &str),
    now: DateTime<Utc>,
) -> Result<bool, ControlError> {
    let Some(declaration) = group.declaration() else {
        return Ok(false);
    };
    declaration.past_start_by(name, started_for(group, request), now)
}

/// Each upstream member `request`, a group member, reads without waiting for, with its latest attempt and that attempt's status now; empty outside a group or when it excludes none.
pub(crate) async fn not_waited_for<H: RunHost>(
    transaction: ControlTransaction,
    request: &H::Request,
) -> Result<(ControlTransaction, Vec<NotWaitedFor>), ControlError> {
    let (Some(parent_id), Some(name)) = (request.parent_run_id(), request.job_key()) else {
        return Ok((transaction, Vec::new()));
    };
    let (transaction, group) = load_group::<H>(transaction, parent_id).await?;
    let Some(excluded) = group
        .declaration()
        .and_then(|declaration| declaration.not_waited_for.get(name))
    else {
        return Ok((transaction, Vec::new()));
    };
    let latest: BTreeMap<&str, JobGroupMember<'_>> = group
        .members()
        .map(|member| (member.job_key, member))
        .collect();
    let facts: Vec<NotWaitedFor> = excluded
        .iter()
        .map(|job| not_waited_fact(job, latest.get(job.as_str())))
        .collect();
    Ok((transaction, facts))
}

/// What a member read without waiting for `job`: its latest attempt `member`, when it has one.
fn not_waited_fact(job: &str, member: Option<&JobGroupMember<'_>>) -> NotWaitedFor {
    NotWaitedFor {
        job_key: job.to_owned(),
        run_id: member.map(|member| member.run_id),
        status: member.map(|member| member.status),
    }
}

/// The members `name` waits for, through the group's ordering.
pub(crate) fn member_dependencies<'a, H: RunHost>(
    group: &'a JobGroupContext<H>,
    name: &str,
) -> BTreeSet<&'a str> {
    group
        .declaration()
        .map(|declaration| declaration.upstream_jobs(name))
        .unwrap_or_default()
}

/// How every node of `request`'s upstream members ended, in the attempts it was decided from, which the member's build decides its own nodes from as one build would; empty for a run outside a group. Each node is read from the latest attempt of its upstream job, by its place among the job's retries rather than when it ended, that recorded it and had ended when this run was claimed, as a retry or resume reruns only part of a job, so a retry that starts later changes nothing here; only upstream jobs with a member in this group run count, and one with no such attempt is refused rather than read in part, as a member is claimed only once every member it runs after has ended, unless its `start_by` deadline passed, when it reads what those members have committed.
pub(crate) async fn upstream_outcomes<H: RunHost>(
    transaction: ControlTransaction,
    request: &H::Request,
) -> Result<(ControlTransaction, Vec<UpstreamOutcome>), ControlError> {
    let (Some(parent_id), Some(_)) = (request.parent_run_id(), request.job_key()) else {
        return Ok((transaction, Vec::new()));
    };
    let (transaction, group) = load_group::<H>(transaction, parent_id).await?;
    let (transaction, mut outcomes) =
        group_upstream_outcomes(transaction, &group, &[request]).await?;
    Ok((
        transaction,
        outcomes.remove(&request.run_id()).unwrap_or_default(),
    ))
}

#[derive(serde::Deserialize)]
struct Attempt {
    run_id: Uuid,
    job_key: Option<String>,
    status: RunStatus,
    claimed_at: Option<DateTime<Utc>>,
    ended_at: Option<DateTime<Utc>>,
    rerun_of_run_id: Option<Uuid>,
}

/// Read each upstream attempt's nodes once, even when several workers saw the same failure.
pub(crate) async fn group_upstream_outcomes<H: RunHost>(
    transaction: ControlTransaction,
    group: &JobGroupContext<H>,
    requests: &[&H::Request],
) -> Result<(ControlTransaction, BTreeMap<Uuid, Vec<UpstreamOutcome>>), ControlError> {
    let members: BTreeSet<&str> = group.members().map(|member| member.job_key).collect();
    let mut needed: Vec<(&H::Request, &str, BTreeSet<&str>)> = Vec::new();
    for &request in requests {
        let Some(name) = request.job_key() else {
            continue;
        };
        let upstream: BTreeSet<_> = member_dependencies(group, name)
            .intersection(&members)
            .copied()
            .collect();
        if !upstream.is_empty() {
            needed.push((request, name, upstream));
        }
    }
    let mut outcomes: BTreeMap<Uuid, Vec<UpstreamOutcome>> = BTreeMap::new();
    if needed.is_empty() {
        return Ok((transaction, outcomes));
    }
    let (mut transaction, rows) = query(transaction,
        "SELECT run_id, job_key, status, claimed_at, ended_at, rerun_of_run_id FROM {prefix}runs WHERE parent_run_id=$1 ORDER BY ended_at, run_id",
        vec![Parameter::Id(group.parent.request_json.run_id())]).await?;
    let history: Vec<Attempt> = rows.into_iter().map(decode_row).collect::<Result<_, _>>()?;
    let previous: BTreeMap<_, _> = history
        .iter()
        .filter_map(|run| Some((run.run_id, run.rerun_of_run_id?)))
        .collect();
    let mut ids: BTreeSet<Uuid> = BTreeSet::new();
    let mut visible: Vec<_> = Vec::new();
    for (request, name, upstream) in needed {
        let cutoff = history
            .iter()
            .find(|run| run.run_id == request.run_id())
            .and_then(|run| run.claimed_at)
            .unwrap_or(transaction.now);
        let attempts: Vec<_> = history
            .iter()
            .filter_map(|run| {
                let job = run.job_key.as_deref()?;
                if !upstream.contains(job) || run.ended_at? > cutoff {
                    return None;
                }
                ids.insert(run.run_id);
                Some((job.to_owned(), run.run_id, run.status))
            })
            .collect();
        visible.push(((request, name, upstream), attempts));
    }
    let mut nodes: BTreeMap<Uuid, Vec<Row>> = BTreeMap::new();
    if !ids.is_empty() {
        let rows;
        (transaction, rows) = query(
            transaction,
            &format!(
                "SELECT n.run_id, n.node_key, n.status, n.skipped_because_of, e.payload \
             FROM {{prefix}}run_nodes n LEFT JOIN recall_events e ON e.storage_id=n.finished_storage_id \
             WHERE n.run_id IN ({}) AND n.kind='node'",
                Parameter::placeholders(1..=ids.len())
            ),
            ids.into_iter().map(Parameter::Id).collect(),
        )
        .await?;
        for row in rows {
            let id = serde_json::from_value(row["run_id"].clone())
                .map_err(|error| ControlError::Invalid(error.to_string()))?;
            nodes.entry(id).or_default().push(row);
        }
    }
    for ((request, name, upstream), attempts) in visible {
        let seeds = visible_outcomes(
            (group, transaction.now),
            (request, name, upstream),
            attempts,
            (&previous, &nodes),
        )?;
        outcomes.insert(request.run_id(), seeds);
    }
    Ok((transaction, outcomes))
}

fn visible_outcomes<H: RunHost>(
    (group, now): (&JobGroupContext<H>, DateTime<Utc>),
    (request, name, upstream): (&H::Request, &str, BTreeSet<&str>),
    mut attempts: Vec<(String, Uuid, RunStatus)>,
    (previous, nodes): (&BTreeMap<Uuid, Uuid>, &BTreeMap<Uuid, Vec<Row>>),
) -> Result<Vec<UpstreamOutcome>, ControlError> {
    let runs_regardless = group.declaration().is_some_and(|declaration| {
        declaration.member_dependency_failure(name) == DependencyFailure::Run
    });
    let ended_order: BTreeMap<Uuid, usize> = attempts
        .iter()
        .enumerate()
        .map(|(order, (_, run_id, _))| (*run_id, order))
        .collect();
    let chain_order = |run_id: &Uuid| {
        let (mut run, mut last_ended, mut attempt) = (*run_id, ended_order[run_id], 0_usize);
        while let Some(earlier) = previous.get(&run) {
            let ended: usize = ended_order.get(earlier).copied().unwrap_or(last_ended);
            (run, last_ended, attempt) = (*earlier, last_ended.max(ended), attempt + 1);
        }
        (last_ended, attempt)
    };
    attempts.sort_by_key(|(_, run_id, _)| chain_order(run_id));
    let ran: BTreeSet<&str> = attempts.iter().map(|(job, _, _)| job.as_str()).collect();
    let past_deadline = past_start_by(group, (request, name), now)?;
    if let Some(job) = upstream
        .iter()
        .find(|job| !ran.contains(**job))
        .filter(|_| !past_deadline)
    {
        return Err(ControlError::Invalid(format!(
            "{name} runs after {job}, which has not ended"
        )));
    }
    let mut ended: BTreeMap<String, EndedNode> = BTreeMap::new();
    for (job, run_id, member) in attempts {
        ended.extend(nodes.get(&run_id).into_iter().flatten().filter_map(|row| {
            let key: String = row.get("node_key")?.as_str()?.to_owned();
            Some((
                key.clone(),
                EndedNode {
                    key,
                    status: row.get("status")?.as_str()?.to_owned(),
                    skipped_because_of: row["skipped_because_of"].as_str().map(str::to_owned),
                    soft_skip: row["payload"]["change"]["change"]["soft_skip"].as_bool()
                        == Some(true),
                    member,
                    job: Some(job.clone()),
                },
            ))
        }));
    }
    let ended: Vec<EndedNode> = ended.into_values().collect();
    Ok(upstream_seeds(&ended, runs_regardless))
}
