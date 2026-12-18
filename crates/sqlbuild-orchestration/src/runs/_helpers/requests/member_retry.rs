//! A person's retry of a member job inside its group run, which is still going, published with its audit atomically. Retrying a member that is running stops it first.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};
use uuid::Uuid;

use crate::authorization::main::decisions::authorize_person::authorize_person;
use crate::authorization::main::decisions::decide_person_scopes::decide_person_scopes;
use crate::credentials::main::audit::append_audit::append_audit;
use crate::credentials::models::{Action, AuditContext, DefaultRole, PermissionScope};
use crate::runs::_helpers::groups::context::load_group;
use crate::runs::_helpers::groups::lifecycle::{group_change, latest_member_nodes};
use crate::runs::_helpers::groups::selection::{group_upstream_outcomes, member_dependencies};
use crate::runs::_helpers::lifecycle::events::{append_run_event, append_run_events};
use crate::runs::_helpers::lifecycle::queued::queue_members;
use crate::runs::_helpers::lifecycle::retries::member_unfinished;
use crate::runs::_helpers::requests::permissions::{authorize_execution, execution_scopes};
use crate::runs::_helpers::requests::publication::{record_authored, request_retry};
use crate::runs::_helpers::requests::rerun::rerun_scope;
use crate::runs::_helpers::requests::run_id::refuse_derived_run_id;
use crate::runs::constants::{
    BUILT_NODE_STATUSES, MEMBER_RESUME_HELD_EVENT, MEMBER_RETRY_AUDIT_TAG, MEMBER_RETRYING_EVENT,
    RETRY_ACTOR, SKIPPED_RUN_NODE_STATUS,
};
use crate::runs::main::requests::queue_run::queue_run;
use crate::runs::models::{
    JobGroupContext, JobGroupRun, RetryMemberRequest, RetryMemberScope, RunChange, RunOrigin,
    RunRequest, RunStatus,
};
use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::models::{ControlTransaction, Parameter};

/// The member's next attempt, attempt N+1, which its dependents wait for, and the next attempts of the other members its failure blocked; it takes the place of a queued automatic retry and leaves the `[retry]` policy's count alone. Whether it was new.
pub(crate) async fn member_retry_in(
    transaction: ControlTransaction,
    (context, credentials): (&AuditContext, Uuid),
    request: &RetryMemberRequest,
) -> Result<(ControlTransaction, bool), ControlError> {
    refuse_derived_run_id(request.run_id)?;
    let (transaction, rows) = query(
        transaction,
        "SELECT 1 FROM sqb_runs WHERE run_id=$1 AND kind='group'",
        vec![Parameter::Id(request.job_group_run_id)],
    )
    .await?;
    if rows.is_empty() {
        authorize_person(
            transaction,
            (context, credentials),
            &PermissionScope::action(Action::RunRerun, None),
            DefaultRole::None,
        )
        .await?;
        return Err(ControlError::Invalid("group run was not found".into()));
    }
    let (transaction, group) = load_group(transaction, request.job_group_run_id).await?;
    let job = &request.job_key;
    let member = group
        .children
        .iter()
        .find(|child| child.request_json.job_key.as_ref() == Some(job));
    let (transaction, authorized) = authorize_execution(
        transaction,
        (context, credentials),
        (
            member.map_or(&group.parent.request_json, |member| &member.request_json),
            Action::RunRerun,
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
    if group.parent.state.status.is_terminal() || group.parent.state.cancel_requested_at.is_some() {
        return Err(ControlError::Invalid(
            "group run has ended; start a new run instead".into(),
        ));
    }
    let Some(member) = member else {
        return Err(group.no_member(job));
    };
    let latest = &member.request_json;
    let replaced = queued_retry(member);
    let running = matches!(
        member.state.status,
        RunStatus::Launched | RunStatus::Running | RunStatus::Unresponsive
    );
    if member.state.cancel_requested_at.is_some() && !member.state.status.is_terminal() {
        return Err(ControlError::Invalid(format!(
            "{job} is being cancelled; retry it once it ends"
        )));
    }
    if member.state.status == RunStatus::Queued && !replaced {
        return Err(ControlError::Invalid(format!("{job} hasn't started yet")));
    }
    let transaction = if running {
        authorize_execution(
            transaction,
            (context, credentials),
            (latest, Action::RunCancel),
        )
        .await?
        .0
    } else {
        transaction
    };
    let (transaction, (selection, write_set)) =
        retried_nodes(transaction, (request, latest, (replaced, running))).await?;
    let attempt = if replaced {
        latest.member_attempt.unwrap_or(2)
    } else {
        latest.member_attempt.unwrap_or(1).saturating_add(1)
    };
    let frozen = RunRequest {
        run_id: request.run_id,
        origin: RunOrigin::Rerun,
        rerun_of_run_id: Some(latest.run_id),
        chain_run_id: Some(latest.chain_run_id.unwrap_or(latest.run_id)),
        requested_by: authorized.actor.clone(),
        selection,
        write_set,
        retry: None,
        member_attempt: Some(attempt),
        ..latest.clone()
    };
    let (transaction, context) = authorize_execution(
        transaction,
        (context, credentials),
        (&frozen, Action::RunRerun),
    )
    .await?;
    let (transaction, resumed) =
        resumed_attempts(transaction, (&context, credentials), (&group, &frozen)).await?;
    let mut transaction = queue_run(transaction, &frozen).await?;
    if replaced || running {
        let actor = if replaced {
            RETRY_ACTOR.into()
        } else {
            context.actor.clone()
        };
        transaction = group_change(
            transaction,
            (
                latest.run_id,
                RunChange::CancelRequested {
                    actor,
                    reason: format!("replaced by retry {}", request.run_id),
                },
            ),
            None,
        )
        .await?;
    }
    let transaction = queue_resumed(transaction, (&group, &frozen), &resumed).await?;
    let (transaction, _) = append_run_event(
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
                "run_id": latest.run_id,
                "retry_run_id": request.run_id,
                "attempt": attempt,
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
            json!({"location_id": frozen.location_id, "target": frozen.target, "job_key": job, "run_id": request.run_id}),
            json!({"group_run_id": request.job_group_run_id, "source_run_id": latest.run_id}),
            json!({"request": request, "frozen": frozen, "resumed": resumed.iter().map(|(next, _)| next.run_id).collect::<Vec<_>>()}),
        ),
    )
    .await?;
    Ok((transaction, true))
}

/// The next attempt of each other member, of the nodes it skipped because of a node `retry` or another resumed attempt builds again: in an ended member those whose latest record, across its attempts in the group run, is that skip, and in a running one that was told of such a node those it skipped, read when it ends; and every node of a member its `skip` policy ended because a member that runs again ended without success. Each waits for what it reads as the member's dependents do, and ends skipped again, naming the cause, if that fails; a running member's is held until it ends. A member with unfinished nodes of its own is left for its own retry, which still finds them. Each attempt with the actor it was authorized as, in member order; nothing is written, so a denial, which commits its audit, leaves no attempt behind.
async fn resumed_attempts(
    transaction: ControlTransaction,
    (context, credentials): (&AuditContext, Uuid),
    (group, retry): (&JobGroupContext, &RunRequest),
) -> Result<(ControlTransaction, Vec<(RunRequest, String)>), ControlError> {
    let group_id = group.parent.request_json.run_id;
    let (transaction, latest_nodes) = latest_member_nodes(transaction, group_id).await?;
    let running: Vec<_> = group
        .children
        .iter()
        .filter(|member| {
            !member.state.status.is_terminal()
                && member.state.worker_instance.is_some()
                && member.request_json.job_key != retry.job_key
        })
        .map(|member| &member.request_json)
        .collect();
    let (transaction, outcomes) = group_upstream_outcomes(transaction, group, &running).await?;
    let (mut transaction, rows) = query(
        transaction,
        "SELECT run_id, request_json FROM sqb_runs WHERE parent_run_id=$1",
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
    let mut rebuilt: BTreeSet<String> = retry.selection.clone();
    let mut again: BTreeSet<&str> = retry.job_key.as_deref().into_iter().collect();
    let mut resumed: Vec<(usize, RunRequest, String)> = Vec::new();
    let mut grew = true;
    while grew {
        grew = false;
        for (order, member) in group.children.iter().enumerate() {
            let latest = &member.request_json;
            let Some(job) = latest.job_key.as_deref() else {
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
                    .iter()
                    .filter(|((attempt, _), node)| {
                        *attempt == first
                            && node.status == SKIPPED_RUN_NODE_STATUS
                            && (skipped_by_policy
                                || node
                                    .skipped_because_of
                                    .as_ref()
                                    .is_some_and(|cause| rebuilt.contains(cause)))
                    })
                    .map(|((_, key), _)| key.clone())
                    .collect()
            } else if member.state.worker_instance.is_some() {
                let held = outcomes
                    .get(&latest.run_id)
                    .into_iter()
                    .flatten()
                    .filter_map(|seed| seed.root.as_ref())
                    .any(|root| rebuilt.contains(&root.node_key));
                if held {
                    latest.selection.clone()
                } else {
                    BTreeSet::new()
                }
            } else {
                continue;
            };
            if selection.is_empty() {
                continue;
            }
            if member.state.status.is_terminal() && !skipped_by_policy {
                let own;
                (transaction, own) = member_unfinished(transaction, latest).await?;
                if !own.is_empty() {
                    continue;
                }
            }
            let next;
            let original = firsts.get(&first.to_string()).ok_or_else(|| {
                ControlError::Invalid(format!("{job} has no first attempt in this job group run"))
            })?;
            let original: RunRequest = serde_json::from_value(original.clone())
                .map_err(|error| ControlError::Invalid(error.to_string()))?;
            (transaction, next) =
                resume_request(transaction, (latest, retry, original), selection).await?;
            rebuilt.extend(next.selection.iter().cloned());
            again.insert(job);
            resumed.push((order, next, context.actor.clone()));
            grew = true;
        }
    }
    if !resumed.is_empty() {
        let scopes: Vec<_> = resumed
            .iter()
            .flat_map(|(_, next, _)| {
                execution_scopes(next, std::slice::from_ref(next), Action::RunRerun)
            })
            .map(|(scope, _)| scope)
            .collect();
        let decisions;
        (transaction, decisions) =
            decide_person_scopes(transaction, credentials, (&retry.target, &scopes)).await?;
        if scopes
            .iter()
            .any(|scope| scope.target.as_ref() != Some(&retry.target))
            || decisions.is_none_or(|results| results.iter().any(Option::is_some))
        {
            for (_, next, _) in &resumed {
                transaction = authorize_execution(
                    transaction,
                    (context, credentials),
                    (next, Action::RunRerun),
                )
                .await?
                .0;
            }
        }
    }
    resumed.sort_by_key(|(order, _, _)| *order);
    Ok((
        transaction,
        resumed
            .into_iter()
            .map(|(_, next, actor)| (next, actor))
            .collect(),
    ))
}

/// The member's next attempt after `latest`, building `selection` once `retry` has run, with what its first attempt in the group run writes of it, found on the version `latest` runs.
async fn resume_request(
    transaction: ControlTransaction,
    (latest, retry, first): (&RunRequest, &RunRequest, RunRequest),
    selection: BTreeSet<String>,
) -> Result<(ControlTransaction, RunRequest), ControlError> {
    let job = latest.job_key.clone().unwrap_or_default();
    let on_latest = RunRequest {
        snapshot_id: latest.snapshot_id,
        ..first
    };
    let (transaction, (selection, write_set)) =
        rerun_scope(transaction, &on_latest, &selection).await?;
    let attempt = latest.member_attempt.unwrap_or(1).saturating_add(1);
    Ok((
        transaction,
        RunRequest {
            run_id: Uuid::new_v5(&retry.run_id, format!("resume/{job}").as_bytes()),
            origin: RunOrigin::Rerun,
            rerun_of_run_id: Some(latest.run_id),
            chain_run_id: Some(latest.chain_run_id.unwrap_or(latest.run_id)),
            requested_by: retry.requested_by.clone(),
            selection,
            write_set,
            retry: None,
            member_attempt: Some(attempt),
            ..latest.clone()
        },
    ))
}

/// Queue the attempts `resumed_attempts` authorized, each with its group run event; hold a running member's on its run until it ends.
async fn queue_resumed(
    mut transaction: ControlTransaction,
    (group, retry): (&JobGroupContext, &RunRequest),
    resumed: &[(RunRequest, String)],
) -> Result<ControlTransaction, ControlError> {
    let mut requests: Vec<&RunRequest> = Vec::new();
    let mut events: Vec<((Uuid, Uuid), &str, Value)> = Vec::new();
    for (next, actor) in resumed {
        let running = group.children.iter().any(|child| {
            Some(child.request_json.run_id) == next.rerun_of_run_id
                && !child.state.status.is_terminal()
        });
        if running {
            let member = next.rerun_of_run_id.unwrap_or_default();
            events.push((
                (
                    member,
                    Uuid::new_v5(&next.run_id, MEMBER_RESUME_HELD_EVENT.as_bytes()),
                ),
                MEMBER_RESUME_HELD_EVENT,
                json!({"resume": next, "actor": actor, "resumes_after": retry.job_key, "causes": retry.selection}),
            ));
            continue;
        }
        requests.push(next);
        events.push(resume_event(
            (next, &next.selection),
            (next.run_id, actor, retry.job_key.as_deref()),
        ));
    }
    if !requests.is_empty() {
        transaction = queue_members(transaction, requests).await?;
    }
    if !events.is_empty() {
        (transaction, _) = append_run_events(transaction, events).await?;
    }
    Ok(transaction)
}

/// The group run event for resumed attempt `next`, naming the `nodes` that `actor` asked for after the retry of `resumes_after`; one per retry it follows, seeded by that retry's resume ID.
fn resume_event(
    (next, nodes): (&RunRequest, &BTreeSet<String>),
    (seed, actor, resumes_after): (Uuid, &str, Option<&str>),
) -> ((Uuid, Uuid), &'static str, Value) {
    let job = next.job_key.clone().unwrap_or_default();
    (
        (
            next.parent_run_id.unwrap_or_default(),
            Uuid::new_v5(&seed, MEMBER_RETRYING_EVENT.as_bytes()),
        ),
        MEMBER_RETRYING_EVENT,
        json!({
            "resource_kind": "job",
            "resource_name": job,
            "member": {
                "job_key": job,
                "run_id": next.rerun_of_run_id,
                "retry_run_id": next.run_id,
                "attempt": next.member_attempt,
                "requested_by": actor,
                "resumes_after": resumes_after,
                "nodes": nodes,
            }
        }),
    )
}

/// When a member running at a person's retry of another ends, queue one next attempt of the nodes it did skip because of the nodes of each retry held on it, each part authorized at its retry; none if it already has a next attempt, if it has unfinished nodes of its own, was cancelled, or its group run is ending.
pub(crate) async fn resume_held(
    transaction: ControlTransaction,
    run_id: Uuid,
) -> Result<ControlTransaction, ControlError> {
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
        "SELECT request_json, cancel_requested_at FROM sqb_runs WHERE run_id=$1",
        vec![Parameter::Id(run_id)],
    )
    .await?;
    let Some(row) = rows.into_iter().next() else {
        return Ok(transaction);
    };
    let ended: RunRequest = serde_json::from_value(row["request_json"].clone())
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    let Some(group_id) = ended
        .parent_run_id
        .filter(|_| row["cancel_requested_at"].is_null())
    else {
        return Ok(transaction);
    };
    let (transaction, group) = load_group(transaction, group_id).await?;
    let (mut transaction, own) = member_unfinished(transaction, &ended).await?;
    if !own.is_empty()
        || group.parent.state.status.is_terminal()
        || group.parent.state.cancel_requested_at.is_some()
    {
        return Ok(transaction);
    }
    let skipped;
    (transaction, skipped) = query(
        transaction,
        "SELECT node_key, skipped_because_of FROM sqb_run_nodes WHERE run_id=$1 AND kind='node' AND status=$2",
        vec![
            Parameter::Id(run_id),
            Parameter::Text(SKIPPED_RUN_NODE_STATUS.into()),
        ],
    )
    .await?;
    let mut parts: Vec<(RunRequest, String, Option<String>)> = Vec::new();
    for event in held {
        let payload = &event["payload"];
        let mut part: RunRequest = serde_json::from_value(payload["resume"].clone())
            .map_err(|error| ControlError::Invalid(error.to_string()))?;
        let causes: BTreeSet<String> = serde_json::from_value(payload["causes"].clone())
            .map_err(|error| ControlError::Invalid(error.to_string()))?;
        part.selection = skipped
            .iter()
            .filter(|row| {
                row["skipped_because_of"]
                    .as_str()
                    .is_some_and(|cause| causes.contains(cause))
            })
            .filter_map(|row| row["node_key"].as_str().map(str::to_owned))
            .filter(|key| part.selection.contains(key))
            .collect();
        if !part.selection.is_empty() {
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
        "SELECT 1 FROM sqb_runs WHERE rerun_of_run_id=$1 AND parent_run_id=$2",
        vec![Parameter::Id(run_id), Parameter::Id(group_id)],
    )
    .await?;
    if !taken.is_empty() {
        return Ok(transaction);
    }
    next.selection = parts
        .iter()
        .flat_map(|(part, _, _)| part.selection.iter().cloned())
        .collect();
    next.requested_by = actor;
    let first;
    (transaction, first) = first_attempt(
        transaction,
        (group_id, next.job_key.as_deref().unwrap_or_default()),
    )
    .await?;
    let on_next = RunRequest {
        snapshot_id: next.snapshot_id,
        ..first
    };
    (transaction, (next.selection, next.write_set)) =
        rerun_scope(transaction, &on_next, &next.selection).await?;
    transaction = queue_run(transaction, &next).await?;
    for (part, actor, resumes_after) in &parts {
        let (ids, kind, payload) = resume_event(
            (&next, &part.selection),
            (part.run_id, actor, resumes_after.as_deref()),
        );
        (transaction, _) = append_run_event(transaction, ids, kind, payload).await?;
    }
    Ok(transaction)
}

/// Whether the member's latest attempt is an automatic retry no worker has claimed, which a person's retry replaces. A member's first try in a group run the group's own retry queued is requested by the retry too, but has no member attempt: it is not one.
fn queued_retry(member: &JobGroupRun) -> bool {
    member.state.status == RunStatus::Queued
        && member.state.worker_instance.is_none()
        && member.state.cancel_requested_at.is_none()
        && member.request_json.requested_by == RETRY_ACTOR
        && member.request_json.member_attempt.is_some()
}

/// The nodes the retry builds and what it writes: the unfinished nodes of the member's latest attempt, which a replaced retry already selects and a running one has not built yet, or every node of its first attempt.
async fn retried_nodes(
    transaction: ControlTransaction,
    (request, latest, (replaced, running)): (&RetryMemberRequest, &RunRequest, (bool, bool)),
) -> Result<(ControlTransaction, (BTreeSet<String>, BTreeSet<String>)), ControlError> {
    let (transaction, source) = match request.scope {
        RetryMemberScope::UnfinishedNodes => (transaction, latest.clone()),
        RetryMemberScope::WholeJob => {
            first_attempt(transaction, (request.job_group_run_id, &request.job_key)).await?
        }
    };
    let (transaction, selection) = match request.scope {
        RetryMemberScope::WholeJob => (transaction, source.selection.clone()),
        RetryMemberScope::UnfinishedNodes if replaced => (transaction, latest.selection.clone()),
        RetryMemberScope::UnfinishedNodes if running => unbuilt(transaction, latest).await?,
        RetryMemberScope::UnfinishedNodes => member_unfinished(transaction, latest).await?,
    };
    if selection.is_empty() {
        return Err(ControlError::Invalid(format!(
            "{} has no unfinished nodes; retry the whole job instead",
            request.job_key
        )));
    }
    rerun_scope(transaction, &source, &selection).await
}

/// The nodes a running attempt selects and has not built yet.
async fn unbuilt(
    transaction: ControlTransaction,
    running: &RunRequest,
) -> Result<(ControlTransaction, BTreeSet<String>), ControlError> {
    let (transaction, rows) = query(
        transaction,
        &format!(
            "SELECT node_key FROM sqb_run_nodes WHERE run_id=$1 AND kind='node' AND status IN ({BUILT_NODE_STATUSES})"
        ),
        vec![Parameter::Id(running.run_id)],
    )
    .await?;
    let built: BTreeSet<&str> = rows
        .iter()
        .filter_map(|row| row["node_key"].as_str())
        .collect();
    let selection: BTreeSet<String> = running
        .selection
        .iter()
        .filter(|key| !built.contains(key.as_str()))
        .cloned()
        .collect();
    Ok((transaction, selection))
}

/// The member's first attempt in the group run, whose request names every node of the job and what it writes.
async fn first_attempt(
    transaction: ControlTransaction,
    (group_run_id, job_key): (Uuid, &str),
) -> Result<(ControlTransaction, RunRequest), ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT request_json FROM sqb_runs WHERE run_id=$1 AND parent_run_id=$2",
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
    let first: RunRequest = serde_json::from_value(first["request_json"].clone())
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    Ok((transaction, first))
}
