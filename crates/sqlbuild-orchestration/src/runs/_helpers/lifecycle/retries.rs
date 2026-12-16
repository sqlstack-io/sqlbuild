//! Queue the `[retry]` attempts of a run's failures in the same transaction: a top-level job run's as each node fails, a group member's inside its group run when it ends.

use std::collections::{BTreeMap, BTreeSet};

use chrono::TimeDelta;
use serde_json::json;
use uuid::Uuid;

use crate::credentials::models::AuditContext;
use crate::declarations::main::frozen_definitions::frozen_definitions;
use crate::declarations::models::OnFailure;
use crate::runs::_helpers::groups::lifecycle::group_change;
use crate::runs::_helpers::lifecycle::events::append_run_event;
use crate::runs::_helpers::lifecycle::pinned_jobs::{build_settings, narrow_pinned_jobs};
use crate::runs::_helpers::lifecycle::queued::{extend_queued_run, narrow_queued_run};
use crate::runs::_helpers::requests::past_runs::blocked_nodes;
use crate::runs::_helpers::requests::rerun::{frozen_rerun, frozen_retry, rerun_scope};
use crate::runs::constants::{
    FAIL_FAST_SETTING, NODE_FAILED, NODE_PENDING, NODE_RUNNING, RETRY_ACTOR,
    SKIPPED_RUN_NODE_STATUS, UNFINISHED_NODE_STATUSES,
};
use crate::runs::constants::{LOADER_KEY_PREFIX, NODES_PER_STATEMENT};
use crate::runs::constants::{
    MEMBER_RECOVERED_EVENT, MEMBER_RETRYING_EVENT, RETRY_NARROWED_EVENT, RETRYING_EVENT,
};
use crate::runs::main::requests::queue_run::queue_run;
use crate::runs::models::{RerunRequest, RunChange, RunKind, RunOrigin, RunRequest, RunRetry};
use crate::snapshots::main::reads::snapshot_nodes::snapshot_nodes;
use crate::store::constants::UNREADABLE_SNAPSHOT;
use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::models::{ControlTransaction, Parameter};

/// Whether a failed run's retry was queued, and whether it stays inside a group run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum QueuedRetry {
    None,
    Run,
    Member,
}

/// Rerun the unfinished nodes after the policy's delay, unless a cancel of the run was requested, used up its retries, or its retry's ID is already taken. A run whose stored request no longer decodes is not retried: there is nothing to retry it from.
pub(crate) async fn queue_retry(
    transaction: ControlTransaction,
    run_id: Uuid,
) -> Result<(ControlTransaction, QueuedRetry), ControlError> {
    let (transaction, rows) = query(
        transaction,
        &format!(
            "SELECT r.request_json, r.cancel_requested_at, \
             (SELECT COUNT(*) FROM sqb_run_nodes n WHERE n.run_id=r.run_id AND n.kind='node' AND n.status IN ({UNFINISHED_NODE_STATUSES})) AS retryable \
             FROM sqb_runs r WHERE r.run_id=$1"
        ),
        vec![Parameter::Id(run_id)],
    )
    .await?;
    let Some(row) = rows.into_iter().next() else {
        return Ok((transaction, QueuedRetry::None));
    };
    let Ok(source) = serde_json::from_value::<RunRequest>(row["request_json"].clone()) else {
        return Ok((transaction, QueuedRetry::None));
    };
    let retryable = row["retryable"].as_i64().unwrap_or_default() > 0;
    let Some(job_key) = source
        .job_key
        .clone()
        .filter(|_| row["cancel_requested_at"].is_null() && retryable)
    else {
        return Ok((transaction, QueuedRetry::None));
    };
    let (transaction, mut frozen) = frozen_definitions(transaction, [source.snapshot_id]).await?;
    let definitions = frozen.take(source.snapshot_id);
    let Ok(definitions) = definitions else {
        return Ok((not_retried(transaction, run_id).await?, QueuedRetry::None));
    };
    if source.parent_run_id.is_some() {
        let policy = definitions
            .jobs
            .get(&job_key)
            .and_then(|job| job.on_failure);
        return queue_member_retry(transaction, &source, policy).await;
    }
    let policy = definitions
        .jobs
        .get(&job_key)
        .or_else(|| definitions.groups.get(&job_key).map(|group| &group.job))
        .and_then(|job| job.on_failure);
    let Some(policy) = policy else {
        return Ok((transaction, QueuedRetry::None));
    };
    if source.kind == RunKind::JobGroup {
        return queue_group_retry(transaction, &source, policy).await;
    }
    let (transaction, rows) = query(
        transaction,
        &format!(
            "SELECT node_key, status FROM sqb_run_nodes WHERE run_id=$1 AND kind='node' AND status IN ({UNFINISHED_NODE_STATUSES})"
        ),
        vec![Parameter::Id(run_id)],
    )
    .await?;
    let (transaction, covered) = retried_nodes(transaction, run_id).await?;
    let unfinished: BTreeSet<String> = rows
        .iter()
        .filter_map(|row| row["node_key"].as_str())
        .filter(|key| !covered.contains(*key))
        .map(str::to_owned)
        .collect();
    let attempted: BTreeSet<String> = rows
        .iter()
        .filter(|row| row["status"] != SKIPPED_RUN_NODE_STATUS)
        .filter_map(|row| row["node_key"].as_str())
        .filter(|key| unfinished.contains(*key))
        .map(str::to_owned)
        .collect();
    let retry_id = Uuid::new_v5(&run_id, b"retry");
    let (transaction, retried) = retry_nodes(
        transaction,
        &source,
        (retry_id, &unfinished, &attempted),
        policy,
    )
    .await?;
    Ok((
        transaction,
        if retried {
            QueuedRetry::Run
        } else {
            QueuedRetry::None
        },
    ))
}

/// A group run's next attempt when it ends: one rerun of its unfinished nodes after the policy's delay, unless it used up its retries or its retry's ID is already taken.
async fn queue_group_retry(
    transaction: ControlTransaction,
    source: &RunRequest,
    policy: OnFailure,
) -> Result<(ControlTransaction, QueuedRetry), ControlError> {
    let attempt = source
        .retry
        .map_or(1, |retry| retry.attempt.saturating_add(1));
    if attempt > policy.retries {
        return Ok((transaction, QueuedRetry::None));
    }
    let retry_id = Uuid::new_v5(&source.run_id, b"retry");
    let (transaction, taken) = query(
        transaction,
        "SELECT 1 FROM sqb_runs WHERE run_id=$1",
        vec![Parameter::Id(retry_id)],
    )
    .await?;
    if !taken.is_empty() {
        return Ok((transaction, QueuedRetry::None));
    }
    let context = AuditContext {
        actor: RETRY_ACTOR.into(),
        granting_role: "system:scheduler".into(),
        request_id: retry_id,
        ip_address: None,
    };
    let request = RerunRequest {
        run_id: retry_id,
        source_run_id: source.run_id,
        from_failure: true,
        reason: format!("retry {attempt} of {}", policy.retries),
        priority: source.priority,
        nodes: Vec::new(),
    };
    let (transaction, (_, mut frozen)) =
        frozen_rerun(transaction, (&context, None), &request).await?;
    frozen.retry = Some(RunRetry {
        attempt,
        not_before: transaction.now + TimeDelta::seconds(i64::from(policy.retry_delay_seconds)),
    });
    Ok((queue_run(transaction, &frozen).await?, QueuedRetry::Run))
}

/// Retry a node of a top-level job run that failed while the run goes on, with the nodes its failure blocks, once the policy's delay passes; they join the run's automatic retry while it is still queued. A snapshot whose declarations can't be read retries nothing here; the run's end records it as not retried.
pub(crate) async fn queue_node_retry(
    transaction: ControlTransaction,
    (run_id, event_id): (Uuid, Uuid),
    node_key: &str,
) -> Result<ControlTransaction, ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT request_json, cancel_requested_at FROM sqb_runs WHERE run_id=$1",
        vec![Parameter::Id(run_id)],
    )
    .await?;
    let Some(row) = rows.into_iter().next() else {
        return Ok(transaction);
    };
    let source: RunRequest = serde_json::from_value(row["request_json"].clone())
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    let Some(job_key) = source.job_key.clone().filter(|_| {
        row["cancel_requested_at"].is_null()
            && source.parent_run_id.is_none()
            && source.kind != RunKind::JobGroup
    }) else {
        return Ok(transaction);
    };
    let (transaction, mut frozen) = frozen_definitions(transaction, [source.snapshot_id]).await?;
    let definitions = frozen.take(source.snapshot_id);
    let Ok(definitions) = definitions else {
        return Ok(transaction);
    };
    let Some(policy) = definitions
        .jobs
        .get(&job_key)
        .and_then(|job| job.on_failure)
    else {
        return Ok(transaction);
    };
    let (transaction, retried) = retry_now(transaction, (&source, node_key)).await?;
    if retried.is_empty() {
        return Ok(transaction);
    }
    let failed = BTreeSet::from([node_key.to_owned()]);
    let retry_id = Uuid::new_v5(&event_id, b"retry");
    let (transaction, _) =
        retry_nodes(transaction, &source, (retry_id, &retried, &failed), policy).await?;
    Ok(transaction)
}

/// The failed node and the nodes downstream of it in the run, when a retry can build them all now: each reads, within the run's selection, only nodes the retry builds or the run has settled. A loader runs as the selected sources that list it and never as a node of its own, so a node that reads a loader reads those sources and what the loader reads. Otherwise none, and the run's retry when it ends builds them once what they read is built.
async fn retry_now(
    transaction: ControlTransaction,
    (source, failed): (&RunRequest, &str),
) -> Result<(ControlTransaction, BTreeSet<String>), ControlError> {
    let snapshot = snapshot_nodes(&transaction.store, source.snapshot_id).await?;
    let mut nodes = BTreeSet::from([failed.to_owned()]);
    let downstream = blocked_nodes(&snapshot, None, (&nodes, &source.selection));
    let deps = |key: &str| -> Vec<&str> {
        snapshot
            .get(key)
            .and_then(|node| node.definition.get("deps"))
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(serde_json::Value::as_str)
            .collect()
    };
    let mut runs_as: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for selected in &source.selection {
        for dependency in deps(selected) {
            if dependency.starts_with(LOADER_KEY_PREFIX) {
                runs_as.entry(dependency).or_default().push(selected);
            }
        }
    }
    let reads = |key: &str| -> Vec<String> {
        let mut found: Vec<String> = Vec::new();
        let mut pending: Vec<&str> = deps(key);
        while let Some(dependency) = pending.pop() {
            if source.selection.contains(dependency) {
                found.push(dependency.to_owned());
            } else if dependency.starts_with(LOADER_KEY_PREFIX) {
                found.extend(
                    runs_as
                        .get(dependency)
                        .into_iter()
                        .flatten()
                        .map(|selected| (*selected).to_owned()),
                );
                pending.extend(deps(dependency));
            }
        }
        found
    };
    let others: BTreeSet<String> = downstream
        .iter()
        .flat_map(|key| reads(key))
        .filter(|key| key != failed && !downstream.contains(key))
        .collect();
    let (transaction, unsettled) = unsettled_nodes(transaction, source.run_id, &others).await?;
    if !unsettled.is_empty() {
        return Ok((transaction, BTreeSet::new()));
    }
    nodes.extend(downstream);
    Ok((transaction, nodes))
}

/// Which of `nodes` the run has not built: still to run, or failed, skipped, cancelled or never reached, so what they hold is not this run's output.
async fn unsettled_nodes(
    mut transaction: ControlTransaction,
    run_id: Uuid,
    nodes: &BTreeSet<String>,
) -> Result<(ControlTransaction, BTreeSet<String>), ControlError> {
    let mut unsettled: BTreeSet<String> = BTreeSet::new();
    for chunk in nodes.iter().collect::<Vec<_>>().chunks(NODES_PER_STATEMENT) {
        let rows;
        (transaction, rows) = query(
            transaction,
            &format!(
                "SELECT node_key FROM sqb_run_nodes WHERE run_id=$1 AND status IN ('{NODE_PENDING}','{NODE_RUNNING}',{UNFINISHED_NODE_STATUSES}) AND node_key IN ({})",
                Parameter::placeholders(2..=chunk.len() + 1)
            ),
            std::iter::once(Parameter::Id(run_id))
                .chain(chunk.iter().map(|key| Parameter::Text((*key).clone())))
                .collect(),
        )
        .await?;
        unsettled.extend(
            rows.iter()
                .filter_map(|row| row["node_key"].as_str().map(str::to_owned)),
        );
    }
    Ok((transaction, unsettled))
}

/// Retry `nodes` of `source` after the policy's delay, leaving out each `attempted` node that has used up its retries and the nodes downstream of it, and nothing once every node left has: added to the source's automatic retry still queued, or queued as `retry_id`. Whether any node is retried. The retry's node set changes at this event, whichever run the event is on, so the retry's listed event moves with it and a run page holding an older version reads it whole.
async fn retry_nodes(
    transaction: ControlTransaction,
    source: &RunRequest,
    (retry_id, nodes, attempted): (Uuid, &BTreeSet<String>, &BTreeSet<String>),
    policy: OnFailure,
) -> Result<(ControlTransaction, bool), ControlError> {
    let (transaction, chain) = retry_chain(transaction, source.run_id).await?;
    let attempt_of = |key: &String| -> u8 {
        let earlier = chain
            .iter()
            .take_while(|selection| selection.contains(key))
            .count();
        u8::try_from(earlier).unwrap_or(u8::MAX).saturating_add(1)
    };
    let spent: BTreeSet<String> = attempted
        .iter()
        .filter(|key| attempt_of(key) > policy.retries)
        .cloned()
        .collect();
    let mut nodes = nodes.clone();
    if !spent.is_empty() {
        let snapshot = snapshot_nodes(&transaction.store, source.snapshot_id).await?;
        let blocked = blocked_nodes(&snapshot, None, (&spent, &nodes));
        nodes.retain(|key| !spent.contains(key) && !blocked.contains(key));
    }
    let Some(attempt) = nodes
        .iter()
        .map(attempt_of)
        .max()
        .filter(|attempt| *attempt <= policy.retries)
    else {
        return Ok((transaction, false));
    };
    let not_before = transaction.now + TimeDelta::seconds(i64::from(policy.retry_delay_seconds));
    let (transaction, rows) = query(
        transaction,
        "SELECT request_json FROM sqb_runs WHERE rerun_of_run_id=$1 AND requested_by=$2 AND status='queued' AND worker_instance IS NULL AND parent_run_id IS NULL",
        vec![Parameter::Id(source.run_id), Parameter::Text(RETRY_ACTOR.into())],
    )
    .await?;
    let queued: Option<RunRequest> = rows
        .first()
        .map(|row| serde_json::from_value(row["request_json"].clone()))
        .transpose()
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    let mut transaction = transaction;
    let mut extended = None;
    if let Some(queued) = queued {
        let added: BTreeSet<String> = nodes.difference(&queued.selection).cloned().collect();
        if added.is_empty() {
            return Ok((transaction, true));
        }
        let earlier = queued.retry.unwrap_or(RunRetry {
            attempt,
            not_before,
        });
        let (built, writes);
        (transaction, (built, writes)) = rerun_scope(transaction, source, &added).await?;
        let built: BTreeSet<String> = built.difference(&queued.selection).cloned().collect();
        let mut request = queued;
        request.selection.extend(built.iter().cloned());
        request.write_set.extend(writes);
        request.jobs.clone_from(&source.jobs);
        narrow_pinned_jobs(&mut request);
        request.retry = Some(RunRetry {
            attempt: attempt.max(earlier.attempt),
            not_before: not_before.max(earlier.not_before),
        });
        let unclaimed;
        (transaction, unclaimed) = extend_queued_run(transaction, &request, &built).await?;
        extended = unclaimed.then_some((request.run_id, added));
    }
    let (mut transaction, added) = if let Some(extended) = extended {
        (transaction, extended)
    } else {
        let (transaction, taken) = query(
            transaction,
            "SELECT 1 FROM sqb_runs WHERE run_id=$1",
            vec![Parameter::Id(retry_id)],
        )
        .await?;
        if !taken.is_empty() {
            return Ok((transaction, false));
        }
        let (transaction, mut request) = frozen_retry(
            transaction,
            (source.run_id, retry_id),
            (&nodes, retry_reason(attempt, policy)),
        )
        .await?;
        request.retry = Some(RunRetry {
            attempt,
            not_before,
        });
        (queue_run(transaction, &request).await?, (retry_id, nodes))
    };
    let (retry_run_id, added) = added;
    let failed: BTreeSet<&String> = attempted.intersection(&added).collect();
    let cursor;
    (transaction, cursor) = append_run_event(
        transaction,
        (
            source.run_id,
            Uuid::new_v5(
                &retry_run_id,
                added
                    .iter()
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(",")
                    .as_bytes(),
            ),
        ),
        RETRYING_EVENT,
        json!({
            "retry": {
                "run_id": retry_run_id,
                "nodes": added,
                "failed": failed,
                "attempt": attempt.saturating_add(1),
                "attempts": policy.retries.saturating_add(1),
                "delay_seconds": policy.retry_delay_seconds,
                "not_before": not_before,
            }
        }),
    )
    .await?;
    (transaction, _) = query(
        transaction,
        "UPDATE sqb_runs SET node_set_storage_id=$1, last_event_storage_id=$1 WHERE run_id=$2",
        vec![Parameter::Integer(cursor), Parameter::Id(retry_run_id)],
    )
    .await?;
    Ok((transaction, true))
}

/// Cancelling a run also cancels its automatic retries that are still queued, which a failed node may have queued while it ran.
pub(crate) async fn cancel_queued_retries(
    transaction: ControlTransaction,
    run_id: Uuid,
) -> Result<ControlTransaction, ControlError> {
    let (mut transaction, rows) = query(
        transaction,
        "SELECT run_id FROM sqb_runs WHERE rerun_of_run_id=$1 AND requested_by=$2 AND status='queued' \
         AND parent_run_id IS NULL AND cancel_requested_at IS NULL ORDER BY run_id",
        vec![Parameter::Id(run_id), Parameter::Text(RETRY_ACTOR.into())],
    )
    .await?;
    for row in rows {
        let retry_id: Uuid = serde_json::from_value(row["run_id"].clone())
            .map_err(|error| ControlError::Invalid(error.to_string()))?;
        transaction = Box::pin(group_change(
            transaction,
            (
                retry_id,
                RunChange::CancelRequested {
                    actor: RETRY_ACTOR.into(),
                    reason: format!("run {run_id} was cancelled"),
                },
            ),
            None,
        ))
        .await?;
    }
    Ok(transaction)
}

/// A person's rerun takes over the nodes it selects from the queued automatic retries of the same chain of runs: a retry left with no nodes is cancelled, and one left with some builds only those.
pub(crate) async fn replace_queued_retries(
    transaction: ControlTransaction,
    rerun: &RunRequest,
) -> Result<ControlTransaction, ControlError> {
    let (mut transaction, rows) = query(
        transaction,
        "SELECT request_json FROM sqb_runs WHERE requested_by=$1 AND status='queued' AND worker_instance IS NULL \
         AND parent_run_id IS NULL AND kind<>'group' AND cancel_requested_at IS NULL AND location_id=$2 AND target=$3 \
         AND run_id<>$4 ORDER BY run_id",
        vec![
            Parameter::Text(RETRY_ACTOR.into()),
            Parameter::Id(rerun.location_id),
            Parameter::Text(rerun.target.clone()),
            Parameter::Id(rerun.run_id),
        ],
    )
    .await?;
    for row in rows {
        let mut retry: RunRequest = serde_json::from_value(row["request_json"].clone())
            .map_err(|error| ControlError::Invalid(error.to_string()))?;
        if retry.chain_run_id.is_none() || retry.chain_run_id != rerun.chain_run_id {
            continue;
        }
        let kept: BTreeSet<String> = retry
            .selection
            .difference(&rerun.selection)
            .cloned()
            .collect();
        if kept.len() == retry.selection.len() {
            continue;
        }
        let reason = format!("replaced by rerun {}", rerun.run_id);
        if kept.is_empty() {
            transaction = group_change(
                transaction,
                (
                    retry.run_id,
                    RunChange::CancelRequested {
                        actor: RETRY_ACTOR.into(),
                        reason,
                    },
                ),
                None,
            )
            .await?;
            continue;
        }
        let selection;
        (transaction, (selection, retry.write_set)) =
            rerun_scope(transaction, &retry, &kept).await?;
        let removed: BTreeSet<String> = retry.selection.difference(&selection).cloned().collect();
        retry.selection = selection;
        if removed.is_empty() {
            continue;
        }
        narrow_pinned_jobs(&mut retry);
        let unclaimed;
        (transaction, unclaimed) = narrow_queued_run(transaction, &retry, &removed).await?;
        if !unclaimed {
            continue;
        }
        let cursor;
        (transaction, cursor) = append_run_event(
            transaction,
            (
                retry.run_id,
                Uuid::new_v5(&rerun.run_id, retry.run_id.as_bytes()),
            ),
            RETRY_NARROWED_EVENT,
            json!({"nodes": removed, "rerun_run_id": rerun.run_id, "reason": reason}),
        )
        .await?;
        (transaction, _) = query(
            transaction,
            "UPDATE sqb_runs SET node_set_storage_id=$1, last_event_storage_id=$1 WHERE run_id=$2",
            vec![Parameter::Integer(cursor), Parameter::Id(retry.run_id)],
        )
        .await?;
    }
    Ok(transaction)
}

fn retry_reason(attempt: u8, policy: OnFailure) -> String {
    format!("retry {attempt} of {}", policy.retries)
}

/// The selections of the automatic retries that led to `run_id`, from itself back: how many retries each node has used is how many of them, from the first, select it.
async fn retry_chain(
    mut transaction: ControlTransaction,
    run_id: Uuid,
) -> Result<(ControlTransaction, Vec<BTreeSet<String>>), ControlError> {
    let mut chain: Vec<BTreeSet<String>> = Vec::new();
    let mut current = Some(run_id);
    while let Some(run_id) = current
        .take()
        .filter(|_| chain.len() <= usize::from(u8::MAX))
    {
        let rows;
        (transaction, rows) = query(
            transaction,
            "SELECT requested_by, rerun_of_run_id, selection_json FROM sqb_runs WHERE run_id=$1",
            vec![Parameter::Id(run_id)],
        )
        .await?;
        let Some(row) = rows
            .first()
            .filter(|row| row["requested_by"] == RETRY_ACTOR)
        else {
            break;
        };
        chain.push(selection_of(&row["selection_json"])?);
        current = row["rerun_of_run_id"]
            .as_str()
            .map(Uuid::parse_str)
            .transpose()
            .map_err(|error| ControlError::Invalid(error.to_string()))?;
    }
    Ok((transaction, chain))
}

/// Every node the run's automatic retries select, whatever became of them.
async fn retried_nodes(
    transaction: ControlTransaction,
    run_id: Uuid,
) -> Result<(ControlTransaction, BTreeSet<String>), ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT selection_json FROM sqb_runs WHERE rerun_of_run_id=$1 AND requested_by=$2 AND parent_run_id IS NULL",
        vec![Parameter::Id(run_id), Parameter::Text(RETRY_ACTOR.into())],
    )
    .await?;
    let mut nodes: BTreeSet<String> = BTreeSet::new();
    for row in &rows {
        nodes.extend(selection_of(&row["selection_json"])?);
    }
    Ok((transaction, nodes))
}

/// A stored selection, which SQLite returns as text.
fn selection_of(value: &serde_json::Value) -> Result<BTreeSet<String>, ControlError> {
    let parsed = match value {
        serde_json::Value::String(text) => serde_json::from_str(text),
        other => serde_json::from_value(other.clone()),
    };
    parsed.map_err(|error| ControlError::Invalid(format!("stored run selection: {error}")))
}

/// The failed run's status reason also says it was not retried because its snapshot can't be read, unless that is already why it failed.
async fn not_retried(
    transaction: ControlTransaction,
    run_id: Uuid,
) -> Result<ControlTransaction, ControlError> {
    let (transaction, _) = query(
        transaction,
        "UPDATE sqb_runs SET status_reason=CASE WHEN status_reason IS NULL OR status_reason='' THEN $2 \
         ELSE status_reason || '; not retried: ' || $2 END \
         WHERE run_id=$1 AND (status_reason IS NULL OR status_reason<>$2)",
        vec![
            Parameter::Id(run_id),
            Parameter::Text(UNREADABLE_SNAPSHOT.into()),
        ],
    )
    .await?;
    Ok(transaction)
}

/// The member's next attempt inside its running group: its failed and cancelled nodes and those it skipped because of them. The policy's retries count the member's automatic retries in this group run, each a rerun of one of its attempts here, except one cancelled before it started, which a person's attempt replaced. A group run the group's own retry queued has members requested by the retry too; their first tries rerun the earlier group run's members and don't count.
async fn queue_member_retry(
    transaction: ControlTransaction,
    source: &RunRequest,
    policy: Option<OnFailure>,
) -> Result<(ControlTransaction, QueuedRetry), ControlError> {
    let (Some(parent_id), Some(policy)) = (source.parent_run_id, policy) else {
        return Ok((transaction, QueuedRetry::None));
    };
    let (transaction, rows) = query(
        transaction,
        "SELECT COUNT(*) AS used FROM sqb_runs r WHERE r.parent_run_id=$1 AND r.job_key=$2 AND r.requested_by=$3 \
         AND NOT (r.status='cancelled' AND r.started_at IS NULL) \
         AND EXISTS (SELECT 1 FROM sqb_runs a WHERE a.run_id=r.rerun_of_run_id AND a.parent_run_id=$1)",
        vec![
            Parameter::Id(parent_id),
            Parameter::OptionalText(source.job_key.clone()),
            Parameter::Text(RETRY_ACTOR.into()),
        ],
    )
    .await?;
    let used = rows
        .first()
        .and_then(|row| row["used"].as_i64())
        .unwrap_or_default();
    if used >= i64::from(policy.retries) {
        return Ok((transaction, QueuedRetry::None));
    }
    let used = u8::try_from(used).map_err(|error| ControlError::Invalid(error.to_string()))?;
    let attempt = source.member_attempt.unwrap_or(1).saturating_add(1);
    let (transaction, parent) = query(
        transaction,
        "SELECT 1 FROM sqb_runs WHERE run_id=$1 AND status='running' AND cancel_requested_at IS NULL",
        vec![Parameter::Id(parent_id)],
    )
    .await?;
    let retry_id = Uuid::new_v5(&source.run_id, b"retry");
    let (transaction, taken) = query(
        transaction,
        "SELECT 1 FROM sqb_runs WHERE run_id=$1",
        vec![Parameter::Id(retry_id)],
    )
    .await?;
    if parent.is_empty() || !taken.is_empty() {
        return Ok((transaction, QueuedRetry::None));
    }
    let (transaction, selection) = member_unfinished(transaction, source).await?;
    if selection.is_empty() {
        return Ok((transaction, QueuedRetry::None));
    }
    let (transaction, (selection, write_set)) =
        rerun_scope(transaction, source, &selection).await?;
    let not_before = transaction.now + TimeDelta::seconds(i64::from(policy.retry_delay_seconds));
    let request = RunRequest {
        run_id: retry_id,
        origin: RunOrigin::Rerun,
        rerun_of_run_id: Some(source.run_id),
        chain_run_id: Some(source.chain_run_id.unwrap_or(source.run_id)),
        requested_by: RETRY_ACTOR.into(),
        selection,
        write_set,
        retry: Some(RunRetry {
            attempt: used + 1,
            not_before,
        }),
        member_attempt: Some(attempt),
        stale_reads: Vec::new(),
        adhoc_group: None,
        ..source.clone()
    };
    let transaction = queue_run(transaction, &request).await?;
    let job_key = source.job_key.clone().unwrap_or_default();
    let (transaction, _) = append_run_event(
        transaction,
        (
            parent_id,
            Uuid::new_v5(&retry_id, MEMBER_RETRYING_EVENT.as_bytes()),
        ),
        MEMBER_RETRYING_EVENT,
        json!({
            "resource_kind": "job",
            "resource_name": job_key,
            "member": {
                "job_key": job_key,
                "run_id": source.run_id,
                "retry_run_id": retry_id,
                "attempt": attempt,
                "attempts": attempt.saturating_add(policy.retries - used - 1),
                "delay_seconds": policy.retry_delay_seconds,
                "not_before": not_before,
            }
        }),
    )
    .await?;
    Ok((transaction, QueuedRetry::Member))
}

/// What a member's next attempt builds of an ended attempt: its failed, cancelled and unreached nodes, and those it skipped because of them rather than because of another member. A node that skipped itself finished, as did those it held back, except in a fail-fast build: there a node without a cause may be one the stop never reached.
pub(crate) async fn member_unfinished(
    transaction: ControlTransaction,
    source: &RunRequest,
) -> Result<(ControlTransaction, BTreeSet<String>), ControlError> {
    let (transaction, rows) = query(
        transaction,
        &format!(
            "SELECT node_key, status, skipped_because_of FROM sqb_run_nodes WHERE run_id=$1 AND kind='node' \
             AND status IN ({UNFINISHED_NODE_STATUSES})"
        ),
        vec![Parameter::Id(source.run_id)],
    )
    .await?;
    let fail_fast: bool = build_settings((&source.settings, &source.job_settings))
        .get(FAIL_FAST_SETTING)
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let self_skipped: BTreeSet<&str> = rows
        .iter()
        .filter(|row| {
            !fail_fast
                && row["status"] == SKIPPED_RUN_NODE_STATUS
                && row["skipped_because_of"].is_null()
        })
        .filter_map(|row| row["node_key"].as_str())
        .collect();
    let selection: BTreeSet<String> = rows
        .iter()
        .filter(|row| {
            row["status"] == NODE_FAILED
                || match row["skipped_because_of"].as_str() {
                    None => fail_fast || row["status"] != SKIPPED_RUN_NODE_STATUS,
                    Some(cause) => {
                        source.selection.contains(cause) && !self_skipped.contains(cause)
                    }
                }
        })
        .filter_map(|row| row["node_key"].as_str().map(str::to_owned))
        .collect();
    Ok((transaction, selection))
}

/// Record on its group run that a retried member succeeded, and on which attempt.
pub(crate) async fn record_member_recovery(
    transaction: ControlTransaction,
    run_id: Uuid,
) -> Result<ControlTransaction, ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT request_json FROM sqb_runs WHERE run_id=$1",
        vec![Parameter::Id(run_id)],
    )
    .await?;
    let Some(row) = rows.into_iter().next() else {
        return Ok(transaction);
    };
    let request: RunRequest = serde_json::from_value(row["request_json"].clone())
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    let (Some(parent_id), Some(attempt)) = (request.parent_run_id, request.member_attempt) else {
        return Ok(transaction);
    };
    let job_key = request.job_key.unwrap_or_default();
    let (transaction, _) = append_run_event(
        transaction,
        (
            parent_id,
            Uuid::new_v5(&run_id, MEMBER_RECOVERED_EVENT.as_bytes()),
        ),
        MEMBER_RECOVERED_EVENT,
        json!({
            "resource_kind": "job",
            "resource_name": job_key,
            "member": {"job_key": job_key, "run_id": run_id, "attempt": attempt}
        }),
    )
    .await?;
    Ok(transaction)
}
