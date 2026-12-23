//! A person's retry of a member job inside its group run, which is still going, published with its audit atomically. Retrying a member that is running stops it first.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};
use uuid::Uuid;

use crate::run_core::runs::_helpers::groups::lifecycle::group_change;
use crate::run_core::runs::_helpers::groups::lifecycle::latest_member_nodes;
use crate::run_core::runs::_helpers::groups::selection::group_upstream_outcomes;
use crate::run_core::runs::_helpers::lifecycle::events::{append_run_event, append_run_events};
use crate::run_core::runs::constants::{
    BUILT_NODE_STATUSES, MEMBER_RESUME_HELD_EVENT, MEMBER_RETRYING_EVENT, SUPERSEDED_CHILD,
};
use crate::run_core::runs::constants::{
    MEMBER_RETRY_AUDIT_TAG, MEMBER_RETRY_OPERATION, MEMBER_RETRY_PLANS,
};
use crate::run_core::runs::main::groups::load_group::load_group;
use crate::run_core::runs::main::groups::member_dependencies::member_dependencies;
use crate::run_core::runs::main::lifecycle::queue_members::queue_members;
use crate::run_core::runs::models::RunAction;
use crate::run_core::runs::models::{
    JobGroupContext, JobGroupRun, RetryMemberRequest, RetryMemberScope,
};
use crate::run_core::runs::types::RunChangeKind;
use crate::run_core::runs::types::{
    HookFuture, ListedNodeFields, NodeScope, RunHost, RunRequestFields,
};
use dagnet_auth::credentials::main::audit::append_audit::append_audit;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::groups::models::{RetrySource, RunStatus};
use dagnet_server::runs::constants::{
    RETRY_ACTOR, SKIPPED_RUN_NODE_STATUS, UNFINISHED_NODE_STATUSES,
};
use dagnet_server::runs::main::history::record_authored::record_authored;
use dagnet_server::runs::main::history::refuse_derived_run_id::refuse_derived_run_id;
use dagnet_server::runs::main::history::request_retry::request_retry;
use dagnet_server::runs::main::retries::member_unfinished::member_unfinished;
use dagnet_server::runs::main::retries::unfinished_nodes::unfinished_nodes;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, TransactionMode};
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// What a retry of `job` plans from in `group`: every attempt's status, worker, node set and cancel, and the event cursor, which moves with each lifecycle change and node result, of every attempt except those of other members running on a worker. The plan reads such a member's nodes only once it ends, which changes its status, so its progress reports leave the version alone and a busy group can't refuse every retry. A new attempt changes the row set. Heartbeats alone do not invalidate a plan.
pub(crate) async fn group_version(
    transaction: ControlTransaction,
    (group, job): (Uuid, &str),
) -> Result<(ControlTransaction, Vec<dagnet_store::store::types::Row>), ControlError> {
    query(transaction, "SELECT run_id, status, worker_instance, \
        CASE WHEN job_key IS DISTINCT FROM $2 AND worker_instance IS NOT NULL AND status IN ('launched', 'running', 'unresponsive') \
        THEN NULL ELSE last_event_storage_id END AS last_event_storage_id, node_set_storage_id, cancel_requested_at \
        FROM {prefix}runs WHERE (run_id=$1 AND kind='group') OR parent_run_id=$1 ORDER BY run_id",
        vec![Parameter::Id(group), Parameter::Text(job.to_owned())]).await
}

pub(crate) fn retry_source<'a, H: RunHost>(
    group: &'a JobGroupContext<H>,
    job: &str,
) -> Result<(&'a JobGroupRun<H::Request>, RetrySource), ControlError> {
    let member = group
        .children
        .iter()
        .find(|child| child.request_json.job_key() == Some(job));
    if group.parent.state.status.is_terminal() || group.parent.state.cancel_requested_at.is_some() {
        return Err(ControlError::Invalid(
            "group run has ended; start a new run instead".into(),
        ));
    }
    let Some(member) = member else {
        return Err(group.no_member(job));
    };
    let source = member.state.status.retry_source(
        job,
        (
            member.state.cancel_requested_at.is_some(),
            member.state.worker_instance.is_some(),
        ),
        (
            member.request_json.requested_by() == RETRY_ACTOR,
            member.request_json.member_attempt(),
        ),
    )?;
    Ok((member, source))
}

/// Prepare the selections and write sets before asking for the writer. Only an authorized, non-replayed request sees a planning error.
pub(crate) async fn plan_retry<H: RunHost>(
    transaction: ControlTransaction,
    group: &JobGroupContext<H>,
    request: &RetryMemberRequest,
) -> Result<(H::Request, Vec<H::Request>), ControlError> {
    let (member, source) = retry_source(group, &request.job_key)?;
    let latest = &member.request_json;
    let (transaction, (selection, write_set)) =
        retried_nodes::<H>(transaction, (request, latest, source)).await?;
    let attempt = source.attempt(latest.member_attempt());
    let frozen = H::next_attempt(
        latest,
        (request.run_id, attempt),
        (selection, write_set),
        None,
    );
    let (transaction, resumed) = resumed_attempts(transaction, (group, &frozen)).await?;
    commit(transaction).await?;
    Ok((frozen, resumed))
}

/// The next attempt of each other member, of the nodes it skipped because of a node `retry` or another resumed attempt builds again: in an ended member those whose latest record, across its attempts in the group run, is that skip, and in a running one that was told of such a node those it skipped, read when it ends; and every node of a member its `skip` policy ended because a member that runs again ended without success. Each waits for what it reads as the member's dependents do, and ends skipped again, naming the cause, if that fails; a running member's is held until it ends. A member with unfinished nodes of its own is left for its own retry, which still finds them. The attempts stay in member order for authorization and publication.
async fn resumed_attempts<H: RunHost>(
    transaction: ControlTransaction,
    (group, retry): (&JobGroupContext<H>, &H::Request),
) -> Result<(ControlTransaction, Vec<H::Request>), ControlError> {
    let group_id = group.parent.request_json.run_id();
    let (transaction, latest_nodes) = latest_member_nodes::<H>(transaction, group_id).await?;
    let running: Vec<_> = group
        .children
        .iter()
        .filter(|member| {
            !member.state.status.is_terminal()
                && member.state.worker_instance.is_some()
                && member.request_json.job_key() != retry.job_key()
        })
        .map(|member| &member.request_json)
        .collect();
    let (transaction, outcomes) =
        group_upstream_outcomes::<H>(transaction, group, &running).await?;
    let (transaction, rows) = query(
        transaction,
        &format!("SELECT r.run_id, r.request_json FROM {{prefix}}runs r WHERE r.parent_run_id=$1 AND {SUPERSEDED_CHILD}"),
        vec![Parameter::Id(group_id)],
    )
    .await?;
    let firsts: BTreeMap<_, _> = rows
        .into_iter()
        .map(|mut row| {
            (
                row["run_id"].as_str().unwrap_or_default().to_owned(),
                row.remove("request_json").unwrap_or_default(),
            )
        })
        .collect();
    let (mut transaction, rows) = query(transaction, &format!(
        "SELECT n.run_id, n.node_key, n.status, n.skipped_because_of FROM {{prefix}}run_nodes n JOIN {{prefix}}runs r ON r.run_id=n.run_id \
         WHERE r.parent_run_id=$1 AND NOT {SUPERSEDED_CHILD} AND n.kind='node' AND n.status IN ({UNFINISHED_NODE_STATUSES})"),
        vec![Parameter::Id(group_id)]).await?;
    let mut unfinished: BTreeMap<Uuid, Vec<dagnet_store::store::types::Row>> = BTreeMap::new();
    for row in rows {
        let id = serde_json::from_value(row["run_id"].clone())
            .map_err(|error| ControlError::Invalid(error.to_string()))?;
        unfinished.entry(id).or_default().push(row);
    }
    let mut rebuilt: BTreeSet<String> = retry.selection().clone();
    let mut again: BTreeSet<&str> = retry.job_key().into_iter().collect();
    let mut resumed: Vec<(usize, H::Request)> = Vec::new();
    let mut grew = true;
    while grew {
        grew = false;
        for (order, member) in group.children.iter().enumerate() {
            let latest = &member.request_json;
            let Some(job) = latest.job_key() else {
                continue;
            };
            if again.contains(job) {
                continue;
            }
            let first = Uuid::new_v5(&group_id, job.as_bytes());
            let skipped_by_policy = member.state.status == RunStatus::Skipped
                && member_dependencies(group, job)
                    .iter()
                    .any(|upstream| again.contains(upstream));
            let selection: BTreeSet<String> = if member.state.status.is_terminal() {
                latest_nodes
                    .range((first, String::new())..)
                    .take_while(|((attempt, _), _)| *attempt == first)
                    .filter(|(_, node)| {
                        node.status() == SKIPPED_RUN_NODE_STATUS
                            && (skipped_by_policy
                                || node
                                    .skipped_because_of()
                                    .is_some_and(|cause| rebuilt.contains(cause)))
                    })
                    .map(|((_, key), _)| key.clone())
                    .collect()
            } else if member.state.worker_instance.is_some() {
                let held = outcomes
                    .get(&latest.run_id())
                    .into_iter()
                    .flatten()
                    .filter_map(|seed| seed.root.as_ref())
                    .any(|root| rebuilt.contains(&root.node_key));
                if held {
                    latest.selection().clone()
                } else {
                    BTreeSet::new()
                }
            } else {
                continue;
            };
            if selection.is_empty() {
                continue;
            }
            if member.state.status.is_terminal()
                && !skipped_by_policy
                && unfinished
                    .get(&latest.run_id())
                    .is_some_and(|rows| !unfinished_nodes(latest.selection(), rows).is_empty())
            {
                continue;
            }
            let next: H::Request;
            let original = if latest.run_id() == first {
                latest.clone()
            } else {
                let original = firsts.get(&first.to_string()).ok_or_else(|| {
                    ControlError::Invalid(format!(
                        "{job} has no first attempt in this job group run"
                    ))
                })?;
                serde_json::from_value(original.clone())
                    .map_err(|error| ControlError::Invalid(error.to_string()))?
            };
            (transaction, next) =
                resume_request::<H>(transaction, (latest, retry, original), selection).await?;
            rebuilt.extend(next.selection().iter().cloned());
            again.insert(job);
            resumed.push((order, next));
            grew = true;
        }
    }
    resumed.sort_by_key(|(order, _)| *order);
    Ok((
        transaction,
        resumed.into_iter().map(|(_, next)| next).collect(),
    ))
}

/// The member's next attempt after `latest`, building `selection` once `retry` has run, with what its first attempt in the group run writes of it, found on the version `latest` runs.
async fn resume_request<H: RunHost>(
    transaction: ControlTransaction,
    (latest, retry, first): (&H::Request, &H::Request, H::Request),
    selection: BTreeSet<String>,
) -> Result<(ControlTransaction, H::Request), ControlError> {
    let job = latest.job_key().unwrap_or_default().to_owned();
    let mut on_latest = first;
    on_latest.set_snapshot_id(latest.snapshot_id());
    let (transaction, (selection, write_set)) =
        H::rerun_scope(transaction, &on_latest, &selection).await?;
    let attempt = latest.member_attempt().unwrap_or(1).saturating_add(1);
    Ok((
        transaction,
        H::next_attempt(
            latest,
            (
                Uuid::new_v5(&retry.run_id(), format!("resume/{job}").as_bytes()),
                attempt,
            ),
            (selection, write_set),
            Some(retry.requested_by()),
        ),
    ))
}

/// Queue the attempts `resumed_attempts` authorized, each with its group run event; hold a running member's on its run until it ends.
pub(crate) async fn queue_resumed<H: RunHost>(
    mut transaction: ControlTransaction,
    (group, retry): (&JobGroupContext<H>, &H::Request),
    resumed: &[H::Request],
) -> Result<ControlTransaction, ControlError> {
    let mut requests: Vec<&H::Request> = Vec::new();
    let mut events: Vec<((Uuid, Uuid), &str, Value)> = Vec::new();
    for next in resumed {
        let actor = &next.requested_by();
        let running = group.children.iter().any(|child| {
            Some(child.request_json.run_id()) == next.rerun_of_run_id()
                && !child.state.status.is_terminal()
        });
        if running {
            let member = next.rerun_of_run_id().unwrap_or_default();
            events.push((
                (
                    member,
                    Uuid::new_v5(&next.run_id(), MEMBER_RESUME_HELD_EVENT.as_bytes()),
                ),
                MEMBER_RESUME_HELD_EVENT,
                json!({"resume": next, "actor": actor, "resumes_after": retry.job_key(), "causes": retry.selection()}),
            ));
            continue;
        }
        requests.push(next);
        events.push(resume_event::<H>(
            (next, next.selection()),
            (next.run_id(), actor, retry.job_key()),
        ));
    }
    if !requests.is_empty() {
        transaction = queue_members::<H>(transaction, requests).await?;
    }
    if !events.is_empty() {
        (transaction, _) = append_run_events::<H>(transaction, events).await?;
    }
    Ok(transaction)
}

/// The group run event for resumed attempt `next`, naming the `nodes` that `actor` asked for after the retry of `resumes_after`; one per retry it follows, seeded by that retry's resume ID.
fn resume_event<H: RunHost>(
    (next, nodes): (&H::Request, &BTreeSet<String>),
    (seed, actor, resumes_after): (Uuid, &str, Option<&str>),
) -> ((Uuid, Uuid), &'static str, Value) {
    let job = next.job_key().unwrap_or_default().to_owned();
    (
        (
            next.parent_run_id().unwrap_or_default(),
            Uuid::new_v5(&seed, MEMBER_RETRYING_EVENT.as_bytes()),
        ),
        MEMBER_RETRYING_EVENT,
        json!({
            "resource_kind": "job",
            "resource_name": job,
            "member": {
                "job_key": job,
                "run_id": next.rerun_of_run_id(),
                "retry_run_id": next.run_id(),
                "attempt": next.member_attempt(),
                "requested_by": actor,
                "resumes_after": resumes_after,
                "nodes": nodes,
            }
        }),
    )
}

/// When a member running at a person's retry of another ends, queue one next attempt of the nodes it did skip because of the nodes of each retry held on it, each part authorized at its retry; none if it already has a next attempt, if it has unfinished nodes of its own, was cancelled, or its group run is ending.
pub(crate) fn resume_held<'a, H: RunHost>(
    transaction: ControlTransaction,
    run_id: Uuid,
) -> HookFuture<'a, ControlTransaction> {
    Box::pin(async move {
        let (transaction, held) = query(
            transaction,
            "SELECT payload FROM recall_events WHERE run_id=$1 AND invocation_id=$2 AND event_type=$3 ORDER BY storage_id",
            vec![
                Parameter::Text(run_id.to_string()),
                Parameter::Text(format!("scheduler/{run_id}")),
                Parameter::Text(MEMBER_RESUME_HELD_EVENT.into()),
            ],
        )
        .await?;
        if held.is_empty() {
            return Ok(transaction);
        }
        let (transaction, rows) = query(
            transaction,
            "SELECT request_json, cancel_requested_at FROM {prefix}runs WHERE run_id=$1",
            vec![Parameter::Id(run_id)],
        )
        .await?;
        let Some(row) = rows.into_iter().next() else {
            return Ok(transaction);
        };
        let ended: H::Request = serde_json::from_value(row["request_json"].clone())
            .map_err(|error| ControlError::Invalid(error.to_string()))?;
        let Some(group_id) = ended
            .parent_run_id()
            .filter(|_| row["cancel_requested_at"].is_null())
        else {
            return Ok(transaction);
        };
        let (transaction, group) = load_group::<H>(transaction, group_id).await?;
        let (mut transaction, own) =
            member_unfinished(transaction, ended.run_id(), ended.selection()).await?;
        if !own.is_empty()
            || group.parent.state.status.is_terminal()
            || group.parent.state.cancel_requested_at.is_some()
        {
            return Ok(transaction);
        }
        let skipped;
        (transaction, skipped) = query(
            transaction,
            "SELECT node_key, skipped_because_of FROM {prefix}run_nodes WHERE run_id=$1 AND kind='node' AND status=$2",
            vec![
                Parameter::Id(run_id),
                Parameter::Text(SKIPPED_RUN_NODE_STATUS.into()),
            ],
        )
        .await?;
        let mut parts: Vec<(H::Request, String, Option<String>)> = Vec::new();
        for event in held {
            let payload = &event["payload"];
            let mut part: H::Request = serde_json::from_value(payload["resume"].clone())
                .map_err(|error| ControlError::Invalid(error.to_string()))?;
            let causes: BTreeSet<String> = serde_json::from_value(payload["causes"].clone())
                .map_err(|error| ControlError::Invalid(error.to_string()))?;
            let selection: BTreeSet<String> = skipped
                .iter()
                .filter(|row| {
                    row["skipped_because_of"]
                        .as_str()
                        .is_some_and(|cause| causes.contains(cause))
                })
                .filter_map(|row| row["node_key"].as_str().map(str::to_owned))
                .filter(|key| part.selection().contains(key))
                .collect();
            part.set_selection(selection);
            if !part.selection().is_empty() {
                let actor = payload["actor"].as_str().unwrap_or_default().to_owned();
                parts.push((
                    part,
                    actor,
                    payload["resumes_after"].as_str().map(str::to_owned),
                ));
            }
        }
        let Some((mut next, actor, _)) = parts.first().cloned() else {
            return Ok(transaction);
        };
        let taken;
        (transaction, taken) = query(
            transaction,
            "SELECT 1 FROM {prefix}runs WHERE rerun_of_run_id=$1 AND parent_run_id=$2",
            vec![Parameter::Id(run_id), Parameter::Id(group_id)],
        )
        .await?;
        if !taken.is_empty() {
            return Ok(transaction);
        }
        next.set_selection(
            parts
                .iter()
                .flat_map(|(part, _, _)| part.selection().iter().cloned())
                .collect(),
        );
        next.set_requested_by(actor);
        let first;
        (transaction, first) =
            first_attempt::<H>(transaction, (group_id, next.job_key().unwrap_or_default())).await?;
        let mut on_next = first;
        on_next.set_snapshot_id(next.snapshot_id());
        let scope: NodeScope;
        (transaction, scope) = H::rerun_scope(transaction, &on_next, next.selection()).await?;
        next.set_scope(scope);
        transaction = H::queue_run(transaction, &next).await?;
        for (part, actor, resumes_after) in &parts {
            let (ids, kind, payload) = resume_event::<H>(
                (&next, part.selection()),
                (part.run_id(), actor, resumes_after.as_deref()),
            );
            (transaction, _) = append_run_event::<H>(transaction, ids, kind, payload).await?;
        }
        Ok(transaction)
    })
}

/// The nodes the retry builds and what it writes: the unfinished nodes of the member's latest attempt, which a replaced retry already selects and a running one has not built yet, or every node of its first attempt.
async fn retried_nodes<H: RunHost>(
    transaction: ControlTransaction,
    (request, latest, source): (&RetryMemberRequest, &H::Request, RetrySource),
) -> Result<(ControlTransaction, (BTreeSet<String>, BTreeSet<String>)), ControlError> {
    let (transaction, scope) = match request.scope {
        RetryMemberScope::UnfinishedNodes => (transaction, latest.clone()),
        RetryMemberScope::WholeJob => {
            first_attempt::<H>(transaction, (request.job_group_run_id, &request.job_key)).await?
        }
    };
    let (transaction, selection) = match request.scope {
        RetryMemberScope::WholeJob => (transaction, scope.selection().clone()),
        RetryMemberScope::UnfinishedNodes if source == RetrySource::Replace => {
            (transaction, latest.selection().clone())
        }
        RetryMemberScope::UnfinishedNodes if source == RetrySource::Stop => {
            unbuilt::<H>(transaction, latest).await?
        }
        RetryMemberScope::UnfinishedNodes => {
            member_unfinished(transaction, latest.run_id(), latest.selection()).await?
        }
    };
    if selection.is_empty() {
        return Err(ControlError::Invalid(format!(
            "{} has no unfinished nodes; retry the whole job instead",
            request.job_key
        )));
    }
    H::rerun_scope(transaction, &scope, &selection).await
}

/// The nodes a running attempt selects and has not built yet.
async fn unbuilt<H: RunHost>(
    transaction: ControlTransaction,
    running: &H::Request,
) -> Result<(ControlTransaction, BTreeSet<String>), ControlError> {
    let (transaction, rows) = query(
        transaction,
        &format!(
            "SELECT node_key FROM {{prefix}}run_nodes WHERE run_id=$1 AND kind='node' AND status IN ({BUILT_NODE_STATUSES})"
        ),
        vec![Parameter::Id(running.run_id())],
    )
    .await?;
    let built: BTreeSet<&str> = rows
        .iter()
        .filter_map(|row| row["node_key"].as_str())
        .collect();
    let selection: BTreeSet<String> = running
        .selection()
        .iter()
        .filter(|key| !built.contains(key.as_str()))
        .cloned()
        .collect();
    Ok((transaction, selection))
}

/// The member's first attempt in the group run, whose request names every node of the job and what it writes.
async fn first_attempt<H: RunHost>(
    transaction: ControlTransaction,
    (group_run_id, job_key): (Uuid, &str),
) -> Result<(ControlTransaction, H::Request), ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT request_json FROM {prefix}runs WHERE run_id=$1 AND parent_run_id=$2",
        vec![
            Parameter::Id(Uuid::new_v5(&group_run_id, job_key.as_bytes())),
            Parameter::Id(group_run_id),
        ],
    )
    .await?;
    let first = rows.into_iter().next().ok_or_else(|| {
        ControlError::Invalid(format!(
            "{job_key} has no first attempt in this job group run"
        ))
    })?;
    let first: H::Request = serde_json::from_value(first["request_json"].clone())
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    Ok((transaction, first))
}

/// The member's next attempt, attempt N+1, which its dependents wait for, and the next attempts of the other members its failure blocked; it takes the place of a queued automatic retry and leaves the `[retry]` policy's count alone. Whether it was new.
pub(crate) async fn retry_member<H: RunHost>(
    store: &ControlStore,
    (context, credentials): (&AuditContext, Uuid),
    request: &RetryMemberRequest,
) -> Result<(ControlTransaction, bool), ControlError> {
    refuse_derived_run_id(request.run_id)?;
    let mut plans = 0;
    let (transaction, group, plan) = loop {
        plans += 1;
        let read = begin(store, TransactionMode::Read).await?;
        let (read, before) =
            group_version(read, (request.job_group_run_id, &request.job_key)).await?;
        let prepared = if !before.is_empty() {
            let (read, group) = load_group::<H>(read, request.job_group_run_id).await?;
            let plan = plan_retry(read, &group, request).await;
            Some((group, plan))
        } else {
            commit(read).await?;
            None
        };
        let transaction = begin(store, TransactionMode::Write).await?;
        if let Some(writer) = transaction.writer() {
            writer
                .step
                .get_or_init(|| dagnet_store::store::models::LeaseStep {
                    name: MEMBER_RETRY_OPERATION,
                    run_id: Some(request.run_id),
                });
            writer.group.get_or_init(|| request.job_group_run_id);
            writer.principal.get_or_init(|| credentials);
        }
        let (transaction, current) =
            group_version(transaction, (request.job_group_run_id, &request.job_key)).await?;
        if current != before {
            if let Some((group, _)) = prepared
                && group.children.iter().any(|child| {
                    child.request_json.run_id() == request.run_id
                        && child.request_json.job_key() == Some(request.job_key.as_str())
                })
                && before
                    .iter()
                    .map(|row| &row["run_id"])
                    .eq(current.iter().map(|row| &row["run_id"]))
            {
                break (transaction, group, Err(ControlError::GroupChanged));
            }
            if plans >= MEMBER_RETRY_PLANS {
                return Err(ControlError::GroupChanged);
            }
            continue;
        }
        let Some((group, plan)) = prepared else {
            H::authorize_action(transaction, (context, credentials), RunAction::Rerun).await?;
            return Err(ControlError::Invalid("group run was not found".into()));
        };
        break (transaction, group, plan);
    };
    let job = &request.job_key;
    let member = group
        .children
        .iter()
        .find(|child| child.request_json.job_key() == Some(job));
    let (transaction, authorized) = H::authorize_run(
        transaction,
        (context, credentials),
        (
            member.map_or(&group.parent.request_json, |member| &member.request_json),
            RunAction::Rerun,
        ),
    )
    .await?;
    if request.reason.trim().is_empty() {
        return Err(ControlError::Invalid("member retry needs a reason".into()));
    }
    let (transaction, replayed) =
        request_retry(transaction, &authorized, (request.run_id, &json!(request))).await?;
    if replayed {
        return Ok((transaction, false));
    }
    let (member, source) = retry_source(&group, job)?;
    let latest = &member.request_json;
    let transaction = if source == RetrySource::Stop {
        H::authorize_run(
            transaction,
            (context, credentials),
            (latest, RunAction::Cancel),
        )
        .await?
        .0
    } else {
        transaction
    };
    let (mut frozen, mut resumed) = plan?;
    frozen.set_requested_by(authorized.actor.clone());
    for next in &mut resumed {
        next.set_requested_by(authorized.actor.clone());
    }
    let (transaction, context) = H::authorize_run(
        transaction,
        (context, credentials),
        (&frozen, RunAction::Rerun),
    )
    .await?;
    let transaction = H::authorize_runs(
        transaction,
        (&context, credentials),
        (&resumed, RunAction::Rerun),
    )
    .await?;
    let mut transaction = H::queue_run(transaction, &frozen).await?;
    if source != RetrySource::Ended {
        let actor = if source == RetrySource::Replace {
            RETRY_ACTOR.into()
        } else {
            context.actor.clone()
        };
        transaction = group_change::<H>(
            transaction,
            (
                latest.run_id(),
                H::Change::cancel_requested(actor, format!("replaced by retry {}", request.run_id)),
            ),
            None,
        )
        .await?;
    }
    let transaction = queue_resumed(transaction, (&group, &frozen), &resumed).await?;
    let (transaction, _) = append_run_event::<H>(
        transaction,
        (
            request.job_group_run_id,
            Uuid::new_v5(&request.run_id, MEMBER_RETRYING_EVENT.as_bytes()),
        ),
        MEMBER_RETRYING_EVENT,
        json!({
            "resource_kind": "job",
            "resource_name": job,
            "member": {
                "job_key": job,
                "run_id": latest.run_id(),
                "retry_run_id": request.run_id,
                "attempt": frozen.member_attempt(),
                "requested_by": context.actor,
                "scope": request.scope,
            }
        }),
    )
    .await?;
    let transaction =
        record_authored(transaction, &context, (request.run_id, &json!(request))).await?;
    let transaction = append_audit(
        transaction,
        &context,
        (
            Uuid::new_v5(&request.run_id, MEMBER_RETRY_AUDIT_TAG),
            "run.member_retry_requested",
        ),
        (
            json!({"location_id": frozen.location_id(), "target": frozen.target(), "job_key": job, "run_id": request.run_id}),
            json!({"group_run_id": request.job_group_run_id, "source_run_id": latest.run_id()}),
            json!({"request": request, "frozen": frozen, "resumed": resumed.iter().map(|next| next.run_id()).collect::<Vec<_>>()}),
        ),
    )
    .await?;
    Ok((transaction, true))
}
