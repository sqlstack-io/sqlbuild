//! Group membership and failure policy from the parent's publication; a retried member counts once, and a member whose stored request doesn't decode counts by its own columns.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Utc};
use serde::Deserialize;
use uuid::Uuid;

use crate::declarations::main::frozen_definitions::frozen_definitions;
use crate::runs::_helpers::lifecycle::unreadable::unreadable_run_id;
use crate::runs::constants::SUPERSEDED_CHILD;
use crate::runs::models::{
    JobGroupContext, JobGroupRun, RunOrigin, RunRequest, RunRetry, UnreadableMember,
};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::decode_row::decode_row;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// A run that may have started a group run on its own: its request, when it was queued, and the time its schedule tick was due, when it has one.
#[derive(Debug, Deserialize)]
struct GroupRunStart {
    request_json: RunRequest,
    queued_at: DateTime<Utc>,
    scheduled_for: Option<DateTime<Utc>>,
}

/// One member attempt in a group run, superseded or not, and the attempt it reruns: enough to tell whether a person started it.
#[derive(Debug, Deserialize)]
struct MemberAttemptLink {
    run_id: Uuid,
    #[serde(default)]
    rerun_of_run_id: Option<Uuid>,
    #[serde(default)]
    retry: Option<RunRetry>,
}

/// A member attempt's stored request, read only for its links.
#[derive(Debug, Deserialize)]
struct MemberAttemptRow {
    request_json: MemberAttemptLink,
}

/// `groups` holding group run `parent_id`, loaded the first time a caller asks for it, so one transaction reads each group once however many of its members it looks at.
pub(crate) async fn held_group(
    transaction: ControlTransaction,
    parent_id: Uuid,
    mut groups: BTreeMap<Uuid, JobGroupContext>,
) -> Result<(ControlTransaction, BTreeMap<Uuid, JobGroupContext>), ControlError> {
    if groups.contains_key(&parent_id) {
        return Ok((transaction, groups));
    }
    let (transaction, group) = load_group(transaction, parent_id).await?;
    groups.insert(parent_id, group);
    Ok((transaction, groups))
}

pub(crate) async fn load_group(
    transaction: ControlTransaction,
    parent_id: Uuid,
) -> Result<(ControlTransaction, JobGroupContext), ControlError> {
    let (transaction, rows) = query(transaction,
        "SELECT r.request_json, r.queued_at, r.status, r.cancel_requested_at, r.node_counts_json, r.ignored_audit_failures, r.worker_instance FROM sqb_runs r \
         WHERE r.run_id=$1 AND r.kind='group'",
        vec![Parameter::Id(parent_id)]).await?;
    let parent: JobGroupRun = decode_row(
        rows.into_iter()
            .next()
            .ok_or_else(|| ControlError::Invalid("group run is missing".into()))?,
    )?;
    let (transaction, rows) = query(transaction,
        &format!("SELECT r.run_id, r.job_key, r.request_json, r.queued_at, r.status, r.cancel_requested_at, r.node_counts_json, r.ignored_audit_failures, r.worker_instance FROM sqb_runs r \
         WHERE r.parent_run_id=$1 AND NOT {SUPERSEDED_CHILD} ORDER BY r.run_id"),
        vec![Parameter::Id(parent_id)]).await?;
    let (mut children, mut unreadable) = (Vec::new(), Vec::new());
    for row in rows {
        match decode_row::<JobGroupRun>(row.clone()) {
            Ok(child) => children.push(child),
            Err(ControlError::Invalid(detail)) => {
                if unreadable_run_id(&row, &detail).is_some() {
                    unreadable.push(decode_row::<UnreadableMember>(row)?);
                }
            }
            Err(error) => return Err(error),
        }
    }
    let (transaction, mut frozen) =
        frozen_definitions(transaction, [parent.request_json.snapshot_id]).await?;
    let definitions = frozen.take(parent.request_json.snapshot_id);
    let definitions = definitions?;
    let has_deadlines = parent
        .request_json
        .group_declaration(&definitions)
        .is_some_and(|group| !group.start_by.is_empty() || !group.not_before.is_empty());
    let (transaction, started_for) = if has_deadlines {
        started_for(transaction, parent_id).await?
    } else {
        (transaction, None)
    };
    let (transaction, started_by_person) = if started_for.is_some() {
        started_by_person(transaction, parent_id).await?
    } else {
        (transaction, BTreeSet::new())
    };
    Ok((
        transaction,
        JobGroupContext {
            parent,
            children,
            unreadable,
            definitions,
            started_for,
            started_by_person,
        },
    ))
}

/// The member attempts in group run `parent_id` that a person started: a person's retry, or an automatic retry that goes back to one. Superseded attempts count, as an automatic retry supersedes the attempt it retries; an attempt whose stored request doesn't decode starts nothing.
async fn started_by_person(
    transaction: ControlTransaction,
    parent_id: Uuid,
) -> Result<(ControlTransaction, BTreeSet<Uuid>), ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT r.request_json FROM sqb_runs r WHERE r.parent_run_id=$1",
        vec![Parameter::Id(parent_id)],
    )
    .await?;
    let mut attempts: BTreeMap<Uuid, MemberAttemptLink> = BTreeMap::new();
    for row in rows {
        match decode_row::<MemberAttemptRow>(row) {
            Ok(row) => {
                attempts.insert(row.request_json.run_id, row.request_json);
            }
            Err(ControlError::Invalid(_)) => {}
            Err(error) => return Err(error),
        }
    }
    let by_person: BTreeSet<Uuid> = attempts
        .keys()
        .copied()
        .filter(|run_id| {
            let mut attempt = &attempts[run_id];
            while attempt.retry.is_some() {
                let Some(earlier) = attempt.rerun_of_run_id.and_then(|id| attempts.get(&id)) else {
                    return false;
                };
                attempt = earlier;
            }
            attempt.rerun_of_run_id.is_some()
        })
        .collect();
    Ok((transaction, by_person))
}

/// When a schedule or sensor had the group run `run_id` start: the time its schedule tick was due, or failing that when it was queued, as a sensor's run is queued when the sensor asks for it. An automatic retry takes the time of the run it retries, so it keeps that run's deadlines; `None` for any other run, which a person started.
async fn started_for(
    mut transaction: ControlTransaction,
    mut run_id: Uuid,
) -> Result<(ControlTransaction, Option<DateTime<Utc>>), ControlError> {
    loop {
        let rows;
        (transaction, rows) = query(
            transaction,
            "SELECT r.request_json, r.queued_at, t.scheduled_for FROM sqb_runs r \
             LEFT JOIN sqb_ticks t ON t.tick_id=r.tick_id WHERE r.run_id=$1",
            vec![Parameter::Id(run_id)],
        )
        .await?;
        let Some(row) = rows.into_iter().next() else {
            return Ok((transaction, None));
        };
        let start: GroupRunStart = decode_row(row)?;
        let request = &start.request_json;
        match (request.retry, request.rerun_of_run_id, request.origin) {
            (Some(_), Some(source), _) => run_id = source,
            (None, _, RunOrigin::Schedule) => {
                return Ok((
                    transaction,
                    Some(start.scheduled_for.unwrap_or(start.queued_at)),
                ));
            }
            (None, _, RunOrigin::Sensor) => return Ok((transaction, Some(start.queued_at))),
            _ => return Ok((transaction, None)),
        }
    }
}
