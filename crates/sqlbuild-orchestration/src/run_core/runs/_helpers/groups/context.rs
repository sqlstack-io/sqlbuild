//! Group membership and failure policy from the parent's publication; a retried member counts once, and a member whose stored request doesn't decode counts by its own columns.

use crate::run_core::runs::models::{JobGroupContext, JobGroupRun};
use crate::run_core::runs::types::{RunHost, RunRequestFields};
use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Utc};
use serde::Deserialize;
use uuid::Uuid;

use crate::run_core::runs::_helpers::groups::selection::member_dependencies;
use crate::run_core::runs::constants::{MEMBER_CHANGES_PER_TURN, SUPERSEDED_CHILD};
use crate::run_core::runs::models::UnreadableMember;
use crate::run_core::runs::models::{RunOrigin, RunRetry};
use dagnet_server::runs::main::queue::unreadable_run_id::unreadable_run_id;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::decode_row::decode_row;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use dagnet_store::store::types::Row;

/// The columns a group run or one of its members is read with.
const RUN_COLUMNS: &str = "r.request_json, r.queued_at, r.status, r.cancel_requested_at, r.node_counts_json, r.ignored_audit_failures, r.worker_instance";

/// A run that may have started a group run on its own: its request, when it was queued, and the time its schedule tick was due, when it has one.
#[derive(Debug, Deserialize)]
struct GroupRunStart<R> {
    request_json: R,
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
pub(crate) async fn held_group<H: RunHost>(
    transaction: ControlTransaction,
    parent_id: Uuid,
    mut groups: BTreeMap<Uuid, JobGroupContext<H>>,
) -> Result<(ControlTransaction, BTreeMap<Uuid, JobGroupContext<H>>), ControlError> {
    if groups.contains_key(&parent_id) {
        return Ok((transaction, groups));
    }
    let (transaction, group) = load_group::<H>(transaction, parent_id).await?;
    groups.insert(parent_id, group);
    Ok((transaction, groups))
}

/// Members whose stored request decodes, and those whose doesn't.
type DecodedMembers<R> = (Vec<JobGroupRun<R>>, Vec<UnreadableMember>);

/// Member rows split into those whose stored request decodes and those whose doesn't.
fn decode_members<H: RunHost>(rows: Vec<Row>) -> Result<DecodedMembers<H::Request>, ControlError> {
    let (mut children, mut unreadable) = (Vec::new(), Vec::new());
    for row in rows {
        match decode_row::<JobGroupRun<H::Request>>(row.clone()) {
            Ok(child) => children.push(child),
            Err(ControlError::Invalid(detail)) => {
                if unreadable_run_id(&row, &detail).is_some() {
                    unreadable.push(decode_row::<UnreadableMember>(row)?);
                }
            }
            Err(error) => return Err(error),
        }
    }
    Ok((children, unreadable))
}

pub(crate) async fn load_group<H: RunHost>(
    transaction: ControlTransaction,
    parent_id: Uuid,
) -> Result<(ControlTransaction, JobGroupContext<H>), ControlError> {
    let (transaction, rows) = query(
        transaction,
        &format!("SELECT {RUN_COLUMNS} FROM {{prefix}}runs r WHERE r.run_id=$1 AND r.kind='group'"),
        vec![Parameter::Id(parent_id)],
    )
    .await?;
    let parent: JobGroupRun<H::Request> = decode_row(
        rows.into_iter()
            .next()
            .ok_or_else(|| ControlError::Invalid("group run is missing".into()))?,
    )?;
    let (transaction, definitions) =
        H::definitions(transaction, parent.request_json.snapshot_id()).await?;
    with_members::<H>(transaction, (parent, definitions)).await
}

pub(crate) async fn with_members<H: RunHost>(
    transaction: ControlTransaction,
    (parent, definitions): (JobGroupRun<H::Request>, H::Definitions),
) -> Result<(ControlTransaction, JobGroupContext<H>), ControlError> {
    let parent_id = parent.request_json.run_id();
    let (transaction, rows) = query(
        transaction,
        &format!(
            "SELECT r.run_id, r.job_key, {RUN_COLUMNS} FROM {{prefix}}runs r \
         WHERE r.parent_run_id=$1 AND NOT {SUPERSEDED_CHILD} ORDER BY r.run_id"
        ),
        vec![Parameter::Id(parent_id)],
    )
    .await?;
    let (children, unreadable) = decode_members::<H>(rows)?;
    let has_deadlines = H::group_declaration(&parent.request_json, &definitions)
        .is_some_and(|group| !group.start_by.is_empty() || !group.not_before.is_empty());
    let (transaction, started_for) = if has_deadlines {
        started_for::<H>(transaction, parent_id).await?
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

/// Skip pages advance by run ID. Cancellation signals workers first and excludes members already notified.
pub(crate) async fn member_page(
    transaction: ControlTransaction,
    (parent_id, after): (Uuid, Option<Uuid>),
    cancelling: bool,
) -> Result<(ControlTransaction, Vec<Row>, Option<Uuid>), ControlError> {
    let (columns, status, order, cursor) = if cancelling {
        (
            "r.run_id".to_owned(),
            "r.status IN ('queued','launched','running','unresponsive')",
            "r.worker_instance IS NULL, r.run_id",
            None,
        )
    } else {
        (
            format!("r.run_id, r.job_key, {RUN_COLUMNS}"),
            "r.status='queued'",
            "r.run_id",
            after,
        )
    };
    let (transaction, mut rows) = query(transaction,
        &format!("SELECT {columns} FROM {{prefix}}runs r \
         WHERE r.parent_run_id=$1 AND NOT {SUPERSEDED_CHILD} AND {status} AND r.cancel_requested_at IS NULL \
         AND ($2 IS NULL OR r.run_id>$2) ORDER BY {order} LIMIT $3"),
        vec![
            Parameter::Id(parent_id),
            Parameter::OptionalId(cursor),
            Parameter::Integer(MEMBER_CHANGES_PER_TURN as i64 + 1),
        ]).await?;
    if rows.len() <= MEMBER_CHANGES_PER_TURN {
        return Ok((transaction, rows, None));
    }
    rows.truncate(MEMBER_CHANGES_PER_TURN);
    let next = rows
        .last()
        .and_then(|row| unreadable_run_id(row, "a group member page ends at it"));
    Ok((transaction, rows, next))
}

/// The group as a page of its members needs it to decide which to skip: `parent` with its frozen `definitions`, the `page`, and every member of a job a page member runs after, with the run ids of the page's own members. The rest of the group's members are not read.
pub(crate) async fn page_context<H: RunHost>(
    transaction: ControlTransaction,
    (parent, definitions): (JobGroupRun<H::Request>, H::Definitions),
    page: Vec<Row>,
) -> Result<(ControlTransaction, JobGroupContext<H>, BTreeSet<Uuid>), ControlError> {
    let (mut children, mut unreadable) = decode_members::<H>(page)?;
    let paged: BTreeSet<Uuid> = children
        .iter()
        .map(|child| child.request_json.run_id())
        .chain(unreadable.iter().map(|member| member.run_id))
        .collect();
    let parent_id = parent.request_json.run_id();
    let mut group = JobGroupContext {
        parent,
        children: Vec::new(),
        unreadable: Vec::new(),
        definitions,
        started_for: None,
        started_by_person: BTreeSet::new(),
    };
    let upstream: BTreeSet<String> = children
        .iter()
        .filter_map(|child| child.request_json.job_key())
        .flat_map(|name| member_dependencies(&group, name))
        .map(str::to_owned)
        .collect();
    let mut transaction = transaction;
    if !upstream.is_empty() {
        let mut parameters = vec![Parameter::Id(parent_id)];
        parameters.extend(upstream.into_iter().map(Parameter::Text));
        let rows;
        (transaction, rows) = query(
            transaction,
            &format!(
                "SELECT r.run_id, r.job_key, {RUN_COLUMNS} FROM {{prefix}}runs r \
             WHERE r.parent_run_id=$1 AND NOT {SUPERSEDED_CHILD} AND r.job_key IN ({}) ORDER BY r.run_id",
                Parameter::placeholders(2..=parameters.len())
            ),
            parameters,
        )
        .await?;
        let (upstream_children, upstream_unreadable) = decode_members::<H>(rows)?;
        children.extend(
            upstream_children
                .into_iter()
                .filter(|child| !paged.contains(&child.request_json.run_id())),
        );
        unreadable.extend(
            upstream_unreadable
                .into_iter()
                .filter(|member| !paged.contains(&member.run_id)),
        );
    }
    group.children = children;
    group.unreadable = unreadable;
    Ok((transaction, group, paged))
}

/// Lock only the parent. Its pinned definitions and member flags cost one round trip regardless of group size.
pub(crate) async fn advance_rows<H: RunHost>(
    transaction: ControlTransaction,
    parent_id: Uuid,
) -> Result<(ControlTransaction, Vec<Row>), ControlError> {
    let locking = if transaction.is_postgres() {
        " FOR NO KEY UPDATE SKIP LOCKED"
    } else {
        ""
    };
    let body = transaction.hex_column("b.body");
    let mut parameters = vec![Parameter::Id(parent_id)];
    parameters.extend(
        H::DEFINITION_DOCUMENTS
            .iter()
            .map(|kind| Parameter::Text((*kind).into())),
    );
    let kinds = Parameter::placeholders(2..=parameters.len());
    let member =
        format!("FROM {{prefix}}runs r WHERE r.parent_run_id=$1 AND NOT {SUPERSEDED_CHILD}");
    query(transaction,
        &format!("WITH parent AS (SELECT {RUN_COLUMNS}, r.snapshot_id FROM {{prefix}}runs r WHERE r.run_id=$1 AND r.kind='group'{locking}) \
         SELECT p.*, d.kind, {body} AS body, CASE WHEN EXISTS(SELECT 1 {member}) AND NOT EXISTS(SELECT 1 {member} \
         AND r.status IN ('queued','launched','running','unresponsive')) AND NOT EXISTS(SELECT 1 FROM {{prefix}}runs r WHERE r.parent_run_id=$1 AND {SUPERSEDED_CHILD} AND r.status IN ('launched','running','unresponsive')) THEN 1 ELSE 0 END AS settled, \
         CASE WHEN EXISTS(SELECT 1 {member} AND r.status IN ('failed','cancelled','skipped','blocked')) \
         THEN 1 ELSE 0 END AS unsuccessful FROM parent p \
         LEFT JOIN ({{prefix}}snapshot_documents d JOIN {{prefix}}documents b ON b.document_hash=d.document_hash) \
         ON d.snapshot_id=p.snapshot_id AND d.kind IN ({kinds})"), parameters).await
}

/// The member attempts in group run `parent_id` that a person started: a person's retry, or an automatic retry that goes back to one. Superseded attempts count, as an automatic retry supersedes the attempt it retries; an attempt whose stored request doesn't decode starts nothing.
async fn started_by_person(
    transaction: ControlTransaction,
    parent_id: Uuid,
) -> Result<(ControlTransaction, BTreeSet<Uuid>), ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT r.request_json FROM {prefix}runs r WHERE r.parent_run_id=$1",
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
async fn started_for<H: RunHost>(
    mut transaction: ControlTransaction,
    mut run_id: Uuid,
) -> Result<(ControlTransaction, Option<DateTime<Utc>>), ControlError> {
    loop {
        let rows;
        (transaction, rows) = query(
            transaction,
            "SELECT r.request_json, r.queued_at, t.scheduled_for FROM {prefix}runs r \
             LEFT JOIN {prefix}ticks t ON t.tick_id=r.tick_id WHERE r.run_id=$1",
            vec![Parameter::Id(run_id)],
        )
        .await?;
        let Some(row) = rows.into_iter().next() else {
            return Ok((transaction, None));
        };
        let start: GroupRunStart<H::Request> = decode_row(row)?;
        let request = &start.request_json;
        match (request.retry(), request.rerun_of_run_id(), request.origin()) {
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
