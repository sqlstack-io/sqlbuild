//! A person's retry of a member job inside its group run, which is still going, published with its audit atomically. Retrying a member that is running stops it first.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};
use uuid::Uuid;

use crate::authorization::main::decisions::decide_person_scopes::decide_person_scopes;
use crate::authorization::models::Action;
use crate::authorization::types::PermissionScope;
use crate::run_core::runs::_helpers::groups::context::load_group;
use crate::run_core::runs::_helpers::groups::lifecycle::{group_change, latest_member_nodes};
use crate::run_core::runs::_helpers::groups::selection::{
    group_upstream_outcomes, member_dependencies,
};
use crate::run_core::runs::_helpers::lifecycle::events::{append_run_event, append_run_events};
use crate::run_core::runs::_helpers::lifecycle::queued::queue_members;
use dagnet_server::runs::main::retries::member_unfinished::member_unfinished;
use dagnet_server::runs::main::retries::unfinished_nodes::unfinished_nodes;

use crate::runs::_helpers::requests::permissions::{authorize_execution, execution_scopes};
use dagnet_server::runs::main::history::record_authored::record_authored;
use dagnet_server::runs::main::history::request_retry::request_retry;

use crate::run_core::runs::constants::BUILT_NODE_STATUSES;
use crate::run_core::runs::constants::MEMBER_RETRYING_EVENT;
use crate::run_core::runs::constants::SUPERSEDED_CHILD;
use crate::run_core::runs::models::RunOrigin;
use crate::runs::_helpers::requests::rerun::rerun_scope;
use crate::runs::constants::{MEMBER_RESUME_HELD_EVENT, MEMBER_RETRY_AUDIT_TAG};
use crate::runs::main::requests::queue_run::queue_run;
use crate::runs::models::{
    JobGroupContext, JobGroupRun, RetryMemberRequest, RetryMemberScope, RunChange, RunRequest,
};
use dagnet_auth::access::main::decisions::authorize_person::authorize_person;
use dagnet_auth::credentials::main::audit::append_audit::append_audit;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::groups::models::{RetrySource, RunStatus};
use dagnet_server::runs::constants::{
    RETRY_ACTOR, SKIPPED_RUN_NODE_STATUS, UNFINISHED_NODE_STATUSES,
};
use dagnet_server::runs::main::history::refuse_derived_run_id::refuse_derived_run_id;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::ControlStore;
use dagnet_store::store::models::TransactionMode;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// The member's next attempt, attempt N+1, which its dependents wait for, and the next attempts of the other members its failure blocked; it takes the place of a queued automatic retry and leaves the `[retry]` policy's count alone. Whether it was new.
pub(crate) async fn member_retry_in(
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
            let (read, group) =
                load_group::<crate::runs::models::SqlRunHost>(read, request.job_group_run_id)
                    .await?;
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
                    name: crate::runs::constants::MEMBER_RETRY_OPERATION,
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
                    child.request_json.run_id == request.run_id
                        && child.request_json.job_key.as_ref() == Some(&request.job_key)
                })
                && before
                    .iter()
                    .map(|row| &row["run_id"])
                    .eq(current.iter().map(|row| &row["run_id"]))
            {
                break (transaction, group, Err(ControlError::GroupChanged));
            }
            if plans >= crate::runs::constants::MEMBER_RETRY_PLANS {
                return Err(ControlError::GroupChanged);
            }
            continue;
        }
        let Some((group, plan)) = prepared else {
            authorize_person(
                transaction,
                (context, credentials),
                &PermissionScope::action(Action::RunRerun, None),
                DefaultRole::None,
            )
            .await?;
            return Err(ControlError::Invalid("group run was not found".into()));
        };
        break (transaction, group, plan);
    };
    let job = &request.job_key;
    let member = group
        .children
        .iter()
        .find(|child| child.request_json.job_key.as_deref() == Some(job));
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
    let (member, source) = retry_source(&group, job)?;
    let latest = &member.request_json;
    let transaction = if source == RetrySource::Stop {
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
    let (mut frozen, mut resumed) = plan?;
    frozen.requested_by.clone_from(&authorized.actor);
    for next in &mut resumed {
        next.requested_by.clone_from(&authorized.actor);
    }
    let (transaction, context) = authorize_execution(
        transaction,
        (context, credentials),
        (&frozen, Action::RunRerun),
    )
    .await?;
    let transaction = authorize_resumed(transaction, (&context, credentials), &resumed).await?;
    let mut transaction = queue_run(transaction, &frozen).await?;
    if source != RetrySource::Ended {
        let actor = if source == RetrySource::Replace {
            RETRY_ACTOR.into()
        } else {
            context.actor.clone()
        };
        transaction = group_change::<crate::runs::models::SqlRunHost>(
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
    let (transaction, _) = append_run_event::<crate::runs::models::SqlRunHost>(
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
                "attempt": frozen.member_attempt,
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
            json!({"request": request, "frozen": frozen, "resumed": resumed.iter().map(|next| next.run_id).collect::<Vec<_>>()}),
        ),
    )
    .await?;
    Ok((transaction, true))
}

/// What a retry of `job` plans from in `group`: every attempt's status, worker, node set and cancel, and the event cursor, which moves with each lifecycle change and node result, of every attempt except those of other members running on a worker. The plan reads such a member's nodes only once it ends, which changes its status, so its progress reports leave the version alone and a busy group can't refuse every retry. A new attempt changes the row set. Heartbeats alone do not invalidate a plan.
async fn group_version(
    transaction: ControlTransaction,
    (group, job): (Uuid, &str),
) -> Result<(ControlTransaction, Vec<dagnet_store::store::types::Row>), ControlError> {
    query(transaction, "SELECT run_id, status, worker_instance, \
        CASE WHEN job_key IS DISTINCT FROM $2 AND worker_instance IS NOT NULL AND status IN ('launched', 'running', 'unresponsive') \
        THEN NULL ELSE last_event_storage_id END AS last_event_storage_id, node_set_storage_id, cancel_requested_at \
        FROM {prefix}runs WHERE (run_id=$1 AND kind='group') OR parent_run_id=$1 ORDER BY run_id",
        vec![Parameter::Id(group), Parameter::Text(job.to_owned())]).await
}

fn retry_source<'a>(
    group: &'a JobGroupContext,
    job: &str,
) -> Result<(&'a JobGroupRun, RetrySource), ControlError> {
    let member = group
        .children
        .iter()
        .find(|child| child.request_json.job_key.as_deref() == Some(job));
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
            member.request_json.requested_by == RETRY_ACTOR,
            member.request_json.member_attempt,
        ),
    )?;
    Ok((member, source))
}

/// Prepare the selections and write sets before asking for the writer. Only an authorized, non-replayed request sees a planning error.
async fn plan_retry(
    transaction: ControlTransaction,
    group: &JobGroupContext,
    request: &RetryMemberRequest,
) -> Result<(RunRequest, Vec<RunRequest>), ControlError> {
    let (member, source) = retry_source(group, &request.job_key)?;
    let latest = &member.request_json;
    let (transaction, (selection, write_set)) =
        retried_nodes(transaction, (request, latest, source)).await?;
    let attempt = source.attempt(latest.member_attempt);
    let frozen = RunRequest {
        run_id: request.run_id,
        origin: RunOrigin::Rerun,
        rerun_of_run_id: Some(latest.run_id),
        chain_run_id: Some(latest.chain_run_id.unwrap_or(latest.run_id)),
        selection,
        write_set,
        retry: None,
        member_attempt: Some(attempt),
        ..latest.clone()
    };
    let (transaction, resumed) = resumed_attempts(transaction, (group, &frozen)).await?;
    commit(transaction).await?;
    Ok((frozen, resumed))
}

/// Check the batch together. Only the first refused execution needs to record a denial audit.
async fn authorize_resumed(
    mut transaction: ControlTransaction,
    (context, credentials): (&AuditContext, Uuid),
    resumed: &[RunRequest],
) -> Result<ControlTransaction, ControlError> {
    for batch in resumed.chunk_by(|left, right| left.target == right.target) {
        let mut scopes: Vec<PermissionScope> = Vec::new();
        let mut owners: Vec<&RunRequest> = Vec::new();
        for next in batch {
            for (scope, _) in execution_scopes(next, std::slice::from_ref(next), Action::RunRerun) {
                scopes.push(scope);
                owners.push(next);
            }
        }
        let decisions;
        (transaction, decisions) =
            decide_person_scopes(transaction, credentials, (&batch[0].target, &scopes)).await?;
        let denied = decisions.map_or(Some(0), |results| results.iter().position(Option::is_some));
        if let Some(index) = denied {
            transaction = authorize_execution(
                transaction,
                (context, credentials),
                (owners[index], Action::RunRerun),
            )
            .await?
            .0;
        }
    }
    Ok(transaction)
}

/// The next attempt of each other member, of the nodes it skipped because of a node `retry` or another resumed attempt builds again: in an ended member those whose latest record, across its attempts in the group run, is that skip, and in a running one that was told of such a node those it skipped, read when it ends; and every node of a member its `skip` policy ended because a member that runs again ended without success. Each waits for what it reads as the member's dependents do, and ends skipped again, naming the cause, if that fails; a running member's is held until it ends. A member with unfinished nodes of its own is left for its own retry, which still finds them. The attempts stay in member order for authorization and publication.
async fn resumed_attempts(
    transaction: ControlTransaction,
    (group, retry): (&JobGroupContext, &RunRequest),
) -> Result<(ControlTransaction, Vec<RunRequest>), ControlError> {
    let group_id = group.parent.request_json.run_id;
    let (transaction, latest_nodes) =
        latest_member_nodes::<crate::runs::models::SqlRunHost>(transaction, group_id).await?;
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
    let (transaction, outcomes) =
        group_upstream_outcomes::<crate::runs::models::SqlRunHost>(transaction, group, &running)
            .await?;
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
    let mut rebuilt: BTreeSet<String> = retry.selection.clone();
    let mut again: BTreeSet<&str> = retry.job_key.as_deref().into_iter().collect();
    let mut resumed: Vec<(usize, RunRequest)> = Vec::new();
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
                    .range((first, String::new())..)
                    .take_while(|((attempt, _), _)| *attempt == first)
                    .filter(|(_, node)| {
                        node.status == SKIPPED_RUN_NODE_STATUS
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
            if member.state.status.is_terminal()
                && !skipped_by_policy
                && unfinished
                    .get(&latest.run_id)
                    .is_some_and(|rows| !unfinished_nodes(&latest.selection, rows).is_empty())
            {
                continue;
            }
            let next;
            let original = if latest.run_id == first {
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
                resume_request(transaction, (latest, retry, original), selection).await?;
            rebuilt.extend(next.selection.iter().cloned());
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
    resumed: &[RunRequest],
) -> Result<ControlTransaction, ControlError> {
    let mut requests: Vec<&RunRequest> = Vec::new();
    let mut events: Vec<((Uuid, Uuid), &str, Value)> = Vec::new();
    for next in resumed {
        let actor = &next.requested_by;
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
        transaction =
            queue_members::<crate::runs::models::SqlRunHost>(transaction, requests).await?;
    }
    if !events.is_empty() {
        (transaction, _) =
            append_run_events::<crate::runs::models::SqlRunHost>(transaction, events).await?;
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
        "SELECT request_json, cancel_requested_at FROM {prefix}runs WHERE run_id=$1",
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
    let (transaction, group) =
        load_group::<crate::runs::models::SqlRunHost>(transaction, group_id).await?;
    let (mut transaction, own) =
        member_unfinished(transaction, ended.run_id, &ended.selection).await?;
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
        "SELECT 1 FROM {prefix}runs WHERE rerun_of_run_id=$1 AND parent_run_id=$2",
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
        (transaction, _) =
            append_run_event::<crate::runs::models::SqlRunHost>(transaction, ids, kind, payload)
                .await?;
    }
    Ok(transaction)
}

/// The nodes the retry builds and what it writes: the unfinished nodes of the member's latest attempt, which a replaced retry already selects and a running one has not built yet, or every node of its first attempt.
async fn retried_nodes(
    transaction: ControlTransaction,
    (request, latest, source): (&RetryMemberRequest, &RunRequest, RetrySource),
) -> Result<(ControlTransaction, (BTreeSet<String>, BTreeSet<String>)), ControlError> {
    let (transaction, scope) = match request.scope {
        RetryMemberScope::UnfinishedNodes => (transaction, latest.clone()),
        RetryMemberScope::WholeJob => {
            first_attempt(transaction, (request.job_group_run_id, &request.job_key)).await?
        }
    };
    let (transaction, selection) = match request.scope {
        RetryMemberScope::WholeJob => (transaction, scope.selection.clone()),
        RetryMemberScope::UnfinishedNodes if source == RetrySource::Replace => {
            (transaction, latest.selection.clone())
        }
        RetryMemberScope::UnfinishedNodes if source == RetrySource::Stop => {
            unbuilt(transaction, latest).await?
        }
        RetryMemberScope::UnfinishedNodes => {
            member_unfinished(transaction, latest.run_id, &latest.selection).await?
        }
    };
    if selection.is_empty() {
        return Err(ControlError::Invalid(format!(
            "{} has no unfinished nodes; retry the whole job instead",
            request.job_key
        )));
    }
    rerun_scope(transaction, &scope, &selection).await
}

/// The nodes a running attempt selects and has not built yet.
async fn unbuilt(
    transaction: ControlTransaction,
    running: &RunRequest,
) -> Result<(ControlTransaction, BTreeSet<String>), ControlError> {
    let (transaction, rows) = query(
        transaction,
        &format!(
            "SELECT node_key FROM {{prefix}}run_nodes WHERE run_id=$1 AND kind='node' AND status IN ({BUILT_NODE_STATUSES})"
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
    let first: RunRequest = serde_json::from_value(first["request_json"].clone())
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    Ok((transaction, first))
}
