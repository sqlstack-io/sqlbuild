//! A virtual parent advances only from durable child evidence under the scheduler's fence.

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU32;

use serde_json::Value;
use uuid::Uuid;

use crate::declarations::models::Definitions;
use crate::run_core::runs::_helpers::groups::admission::{admitted, limit_waiters};
use crate::run_core::runs::_helpers::groups::context::{
    advance_rows, member_page, page_context, with_members,
};
use crate::run_core::runs::_helpers::groups::decisions::{
    GroupStep, cancelled_after_failure, cancelled_members, group_finished, group_node_results,
    group_step, group_verdict, ignored_audit_failures, member_node_rows, member_skipped,
    members_to_skip, skip_reason,
};
use crate::run_core::runs::_helpers::groups::member_failures::member_failures;
use crate::run_core::runs::_helpers::groups::reason::group_reason;
use crate::run_core::runs::_helpers::lifecycle::finished_nodes::{
    publish_group_end, publish_node_finishes,
};
use crate::run_core::runs::_helpers::lifecycle::publish_change::publish_change;
use dagnet_server::runs::constants::UNFINISHED_NODE_STATUSES;

use crate::run_core::runs::models::RunKind;
use crate::runs::models::{JobGroupContext, RunChange, RunChangeRequest, RunNodeRecord, RunRecord};
use crate::runs::types::MemberSkip;
use crate::runs::types::QueueCandidate;
use crate::snapshots::main::reads::decode_documents::decode_documents;
use crate::snapshots::main::reads::snapshot_database_files::snapshot_database_files;
use dagnet_server::groups::models::{JobGroupMember, RunStatus};
use dagnet_server::runs::main::claims::reserve_claims::reserve_claims;
use dagnet_server::runs::main::liveness::cancellations::cancellations;
use dagnet_server::runs::main::queue::admission_limits::admission_limits;
use dagnet_server::runs::main::queue::earlier_waiter_blocks::earlier_waiter_blocks;
use dagnet_server::runs::main::queue::unreadable_run_id::unreadable_run_id;
use dagnet_server::runs::models::ChangingRun;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::decode_row::decode_row;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use dagnet_store::store::types::Row;

/// Callers have already checked leadership; the surrounding transaction fences the entire advance.
pub(crate) async fn group_change(
    transaction: ControlTransaction,
    (run_id, change): (Uuid, RunChange),
    origin: Option<&str>,
) -> Result<ControlTransaction, ControlError> {
    let (transaction, rows) = query(transaction,
        "SELECT r.status, r.cancel_requested_at, r.node_counts_json, r.worker_instance FROM {prefix}runs r WHERE r.run_id=$1",
        vec![Parameter::Id(run_id)]).await?;
    let state: ChangingRun = decode_row(
        rows.into_iter()
            .next()
            .ok_or_else(|| ControlError::Invalid("group run is missing".into()))?,
    )?;
    let event_id = Uuid::new_v5(
        &run_id,
        &serde_json::to_vec(&change).map_err(|error| ControlError::Invalid(error.to_string()))?,
    );
    publish_change::<crate::runs::models::SqlRunHost>(
        transaction,
        (
            &RunChangeRequest {
                event_id,
                run_id,
                claim_id: state.worker_instance,
                change,
            },
            &state,
        ),
        origin,
    )
    .await
}

/// Advance one member page after `after`. Return the last member for another page, or the parent ID to finish a settled group in a separate turn after its admission attempt.
pub(crate) async fn advance_group(
    transaction: ControlTransaction,
    (parent_id, after, origin): (Uuid, Option<Uuid>, Option<&str>),
    limits: &BTreeMap<String, NonZeroU32>,
    eligible: Option<&BTreeSet<(Uuid, String)>>,
) -> Result<(ControlTransaction, Option<Uuid>), ControlError> {
    let (mut transaction, mut rows) =
        advance_rows::<crate::runs::models::SqlRunHost>(transaction, parent_id).await?;
    let Some(first) = rows.first() else {
        let (transaction, rows) = query(
            transaction,
            "SELECT run_id FROM {prefix}runs WHERE run_id=$1 AND kind='group'",
            vec![Parameter::Id(parent_id)],
        )
        .await?;
        if rows.is_empty() {
            return Err(ControlError::Invalid("group run is missing".into()));
        }
        crate::health::main::log_server_line::log_server_line(&format!(
            "group_parent_locked run_id={parent_id} action=retry_next_pass"
        ));
        return Ok((transaction, None));
    };
    let settled = first["settled"].as_i64() == Some(1);
    let unsuccessful = first["unsuccessful"].as_i64() == Some(1);
    let parent = decode_row(first.clone())?;
    let step = group_step::<crate::runs::models::SqlRunHost>(&parent, transaction.now);
    if step == GroupStep::Ended {
        return Ok((transaction, None));
    }
    rows.retain(|row| !row["kind"].is_null());
    let documents = tokio::task::spawn_blocking(move || decode_documents(rows)).await??;
    let definitions = Definitions::frozen(parent.request_json.snapshot_id, &documents)?;
    if settled && (step != GroupStep::Start || after == Some(parent_id)) {
        let (transaction, group) =
            with_members::<crate::runs::models::SqlRunHost>(transaction, (parent, definitions))
                .await?;
        return Ok((finish_group(transaction, &group, origin).await?, None));
    }
    let mut next = None;
    match step {
        GroupStep::Ended | GroupStep::Wait => {}
        GroupStep::Cancel => {
            let page;
            (transaction, page, next) = member_page(transaction, (parent_id, after), true).await?;
            for run_id in page
                .iter()
                .filter_map(|row| unreadable_run_id(row, "a group member to cancel"))
            {
                transaction = group_change(
                    transaction,
                    (
                        run_id,
                        RunChange::CancelRequested {
                            actor: "system:group".into(),
                            reason: "parent group cancellation requested".into(),
                        },
                    ),
                    origin,
                )
                .await?;
            }
        }
        GroupStep::Skip if unsuccessful => {
            let page;
            (transaction, page, next) = member_page(transaction, (parent_id, after), false).await?;
            let (group, paged);
            (transaction, group, paged) = page_context::<crate::runs::models::SqlRunHost>(
                transaction,
                (parent, definitions),
                page,
            )
            .await?;
            let skips: Vec<MemberSkip<'_>> =
                members_to_skip::<crate::runs::models::SqlRunHost>(&group)
                    .into_iter()
                    .filter(|(request, _)| paged.contains(&request.run_id))
                    .collect();
            transaction = skip_blocked_members(transaction, skips, origin).await?;
        }
        GroupStep::Skip => {}
        GroupStep::Start => {
            let (group, held_back);
            (transaction, group) =
                with_members::<crate::runs::models::SqlRunHost>(transaction, (parent, definitions))
                    .await?;
            (transaction, held_back) =
                start_group(transaction, (&group, origin), limits, eligible).await?;
            if !held_back && settled {
                return Ok((transaction, Some(parent_id)));
            }
        }
    }
    Ok((transaction, next))
}

/// Starts the queued group once its members' write claims are reserved; whether an earlier waiter for the same limits goes first instead, so nothing else happens to the group this time.
async fn start_group(
    transaction: ControlTransaction,
    (group, origin): (&JobGroupContext, Option<&str>),
    limits: &BTreeMap<String, NonZeroU32>,
    eligible: Option<&BTreeSet<(Uuid, String)>>,
) -> Result<(ControlTransaction, bool), ControlError> {
    let parent = &group.parent;
    let members = || group.children.iter().map(|child| &child.request_json);
    let admission = admitted(&parent.request_json, members());
    let (transaction, files) = snapshot_database_files(
        transaction,
        &BTreeSet::from([parent.request_json.snapshot_id]),
    )
    .await?;
    let file: Option<&str> = files
        .get(&parent.request_json.snapshot_id)
        .map(String::as_str);
    let wanted = admission_limits(&parent.request_json, members(), file);
    let (transaction, waiters) =
        limit_waiters::<crate::runs::models::SqlRunHost>(transaction, eligible).await?;
    let candidate = QueueCandidate {
        request_json: parent.request_json.clone(),
        queued_at: parent.queued_at,
    };
    if earlier_waiter_blocks(&waiters, &candidate, &wanted) {
        return Ok((transaction, true));
    }
    let (transaction, _) = query(transaction, "SAVEPOINT group_claim", vec![]).await?;
    let (mut transaction, reserved) = reserve_claims(transaction, &admission, limits, file).await?;
    if reserved {
        transaction = group_change(
            transaction,
            (parent.request_json.run_id, RunChange::Started),
            origin,
        )
        .await?;
    } else {
        (transaction, _) = query(transaction, "ROLLBACK TO SAVEPOINT group_claim", vec![]).await?;
    }
    let (transaction, _) = query(transaction, "RELEASE SAVEPOINT group_claim", vec![]).await?;
    Ok((transaction, false))
}

/// End each queued member whose policy is `skip` once a job it depends on ended without success, naming who cancelled that job when someone did. Its nodes end skipped together, in statements that do not grow with their number; a failed audit it was to rerun alone has no node row, so it simply doesn't run.
async fn skip_blocked_members(
    mut transaction: ControlTransaction,
    skips: Vec<MemberSkip<'_>>,
    origin: Option<&str>,
) -> Result<ControlTransaction, ControlError> {
    for (request, upstream) in skips {
        let cancellation;
        (transaction, cancellation) =
            cancellations::<crate::runs::models::RunChangeRequest>(transaction, &[upstream.run_id])
                .await?;
        let reason = skip_reason(&upstream, cancellation.get(&upstream.run_id));
        let order = transaction.byte_order("n.node_key");
        let rows;
        (transaction, rows) = query(transaction,
            &format!("SELECT n.node_key, n.skipped_because_of FROM {{prefix}}run_nodes n WHERE n.run_id=$1 AND n.kind='node' \
             AND n.status IN ({UNFINISHED_NODE_STATUSES}) ORDER BY CASE n.status WHEN 'failed' THEN 0 ELSE 1 END, {order} LIMIT 1"),
            vec![Parameter::Id(upstream.run_id)]).await?;
        let cause: Option<String> = rows.first().and_then(|row| {
            row["skipped_because_of"]
                .as_str()
                .or_else(|| row["node_key"].as_str())
                .map(str::to_owned)
        });
        let (nodes, finished) =
            member_skipped::<crate::runs::models::SqlRunHost>(request, cause.as_deref(), reason);
        transaction = publish_node_finishes::<crate::runs::models::SqlRunHost>(
            transaction,
            request.run_id,
            nodes,
        )
        .await?;
        transaction = group_change(transaction, (request.run_id, finished), origin).await?;
    }
    Ok(transaction)
}

/// Store the group's node results from its members, in statements that do not grow with their number, then end it with the verdict `group_verdict` gives.
async fn finish_group(
    transaction: ControlTransaction,
    group: &JobGroupContext,
    origin: Option<&str>,
) -> Result<ControlTransaction, ControlError> {
    let parent = &group.parent;
    let parent_id = parent.request_json.run_id;
    let (mut transaction, mut groups) = group_node_rows(transaction, &[parent_id]).await?;
    let nodes: BTreeMap<String, (RunNodeRecord, bool)> =
        groups.remove(&parent_id).unwrap_or_default();
    let failures;
    (transaction, failures) =
        member_failures::<crate::runs::models::RunChange>(transaction, parent_id).await?;
    let (changes, outcomes, facts) = group_node_results::<crate::runs::models::SqlRunHost>(
        &parent.request_json.selection,
        &nodes,
        failures,
    )?;
    let cancelled = cancelled_members(group);
    let earlier_failure;
    (transaction, earlier_failure) =
        failed_before_cancel(transaction, (parent_id, &cancelled)).await?;
    let verdict = group_verdict(group, (&outcomes, &facts), earlier_failure);
    let reason;
    (transaction, reason) =
        group_reason::<crate::runs::models::SqlRunHost>(transaction, (group, &verdict), &nodes)
            .await?;
    let mut tail: Vec<RunChange> = Vec::new();
    if let Some(count) = ignored_audit_failures(group) {
        tail.push(RunChange::AuditFailuresIgnored { count });
    }
    tail.push(group_finished::<crate::runs::models::RunChange>(
        &verdict, reason,
    ));
    publish_group_end::<crate::runs::models::SqlRunHost>(
        transaction,
        parent,
        (changes, tail),
        origin,
    )
    .await
}

/// Whether a member that ended cancelled was cancelled after a failure it never recovered from: following its earlier attempts back past cancelled ones, such as a failure whose retry was then cancelled, the first that ran to an end failed. That failure still fails the group.
async fn failed_before_cancel(
    transaction: ControlTransaction,
    (parent_id, cancelled): (Uuid, &[JobGroupMember<'_>]),
) -> Result<(ControlTransaction, bool), ControlError> {
    if cancelled.is_empty() {
        return Ok((transaction, false));
    }
    let (transaction, rows) = query(
        transaction,
        "SELECT run_id, rerun_of_run_id, status FROM {prefix}runs WHERE parent_run_id=$1",
        vec![Parameter::Id(parent_id)],
    )
    .await?;
    let mut attempts: BTreeMap<Uuid, (Option<Uuid>, RunStatus)> = BTreeMap::new();
    for row in &rows {
        let earlier: Option<Uuid> = serde_json::from_value(row["rerun_of_run_id"].clone())
            .map_err(|error| ControlError::Invalid(error.to_string()))?;
        let status: RunStatus = serde_json::from_value(row["status"].clone())
            .map_err(|error| ControlError::Invalid(error.to_string()))?;
        attempts.insert(stored_id(&row["run_id"])?, (earlier, status));
    }
    Ok((transaction, cancelled_after_failure(attempts, cancelled)))
}

/// Only the status and skip cause used by retries and failure reports, from the latest attempt that ran each node.
pub(crate) async fn latest_member_nodes(
    transaction: ControlTransaction,
    parent_id: Uuid,
) -> Result<(ControlTransaction, BTreeMap<(Uuid, String), RunNodeRecord>), ControlError> {
    let (transaction, rows) = query(transaction,
        "SELECT n.run_id, n.node_key, n.status, n.skipped_because_of, r.rerun_of_run_id AS previous_attempt \
         FROM {prefix}run_nodes n JOIN {prefix}runs r ON r.run_id=n.run_id \
         WHERE r.parent_run_id=$1 AND n.kind='node' ORDER BY r.run_id, n.node_key",
        vec![Parameter::Id(parent_id)]).await?;
    Ok((transaction, latest_attempts(rows)?))
}

/// Each of these group runs' own nodes as its members ran them (`member_node_rows`), in one read whatever their number. `finish_group` stores these rows, and the group's counts while it runs are these rows counted, so the two never disagree.
async fn group_node_rows(
    transaction: ControlTransaction,
    parent_ids: &[Uuid],
) -> Result<
    (
        ControlTransaction,
        BTreeMap<Uuid, BTreeMap<String, (RunNodeRecord, bool)>>,
    ),
    ControlError,
> {
    let placeholders: Vec<String> = (1..=parent_ids.len())
        .map(|index| format!("${index}"))
        .collect();
    let placeholders = placeholders.join(", ");
    let (transaction, rows) = query(transaction, &format!(
        "SELECT n.run_id, n.node_key, n.status, n.rows_affected, n.table_rows, n.no_change_reason, n.error_code, n.skipped_because_of, \
         n.warning_count, r.rerun_of_run_id AS previous_attempt, COALESCE(r.parent_run_id, r.run_id) AS group_run_id \
         FROM {{prefix}}run_nodes n JOIN {{prefix}}runs r ON r.run_id=n.run_id \
         WHERE (r.parent_run_id IN ({placeholders}) OR r.run_id IN ({placeholders})) AND n.kind='node' ORDER BY r.run_id, n.node_key"),
        parent_ids.iter().copied().map(Parameter::Id).collect()).await?;
    let mut own: BTreeMap<Uuid, Vec<RunNodeRecord>> = BTreeMap::new();
    let mut members: BTreeMap<Uuid, Vec<Row>> = BTreeMap::new();
    for row in rows {
        let group_id = stored_id(&row["group_run_id"])?;
        if stored_id(&row["run_id"])? == group_id {
            own.entry(group_id).or_default().push(decode_row(row)?);
        } else {
            members.entry(group_id).or_default().push(row);
        }
    }
    let mut groups: BTreeMap<Uuid, BTreeMap<String, (RunNodeRecord, bool)>> = BTreeMap::new();
    for (group_id, own) in own {
        let latest = latest_attempts(members.remove(&group_id).unwrap_or_default())?;
        groups.insert(
            group_id,
            member_node_rows::<crate::runs::models::SqlRunHost>(own, latest.into_values()),
        );
    }
    Ok((transaction, groups))
}

/// Each started group's node counts as `finish_group` will store them, in one statement for every started group listed.
pub(crate) async fn live_group_counts(
    transaction: ControlTransaction,
    runs: &mut [RunRecord],
) -> Result<ControlTransaction, ControlError> {
    let started: Vec<Uuid> = runs
        .iter()
        .filter(|run| {
            run.kind == RunKind::JobGroup
                && run.status != RunStatus::Queued
                && !run.status.is_terminal()
        })
        .map(|run| run.run_id)
        .collect();
    if started.is_empty() {
        return Ok(transaction);
    }
    let (transaction, mut groups) = group_node_rows(transaction, &started).await?;
    for run in runs.iter_mut() {
        let Some(nodes) = groups.remove(&run.run_id) else {
            continue;
        };
        let mut counts: BTreeMap<String, i64> = BTreeMap::new();
        for (node, _) in nodes.values() {
            *counts.entry(node.status.clone()).or_default() += 1;
        }
        run.node_counts_json = counts;
    }
    Ok(transaction)
}

/// Each node's record from its member's latest attempt, keyed by the member's first attempt in the group run and the node.
fn latest_attempts(
    rows: Vec<Row>,
) -> Result<BTreeMap<(Uuid, String), RunNodeRecord>, ControlError> {
    let mut latest: BTreeMap<(Uuid, String), (usize, RunNodeRecord)> = BTreeMap::new();
    let previous: BTreeMap<Uuid, Uuid> = rows
        .iter()
        .map(previous_attempt)
        .filter_map(Result::transpose)
        .collect::<Result<_, ControlError>>()?;
    let runs: BTreeSet<Uuid> = rows
        .iter()
        .map(|row| stored_id(&row["run_id"]))
        .collect::<Result<_, ControlError>>()?;
    for row in rows {
        let (mut first, mut attempt) = (stored_id(&row["run_id"])?, 1);
        while let Some(earlier) = previous
            .get(&first)
            .filter(|earlier| runs.contains(*earlier))
        {
            (first, attempt) = (*earlier, attempt + 1);
        }
        let node: RunNodeRecord = decode_row(row)?;
        let key = (first, node.node_key.clone());
        if latest.get(&key).is_none_or(|(seen, _)| attempt > *seen) {
            latest.insert(key, (attempt, node));
        }
    }
    Ok(latest
        .into_iter()
        .map(|(key, (_, node))| (key, node))
        .collect())
}

/// A stored run ID column.
fn stored_id(value: &Value) -> Result<Uuid, ControlError> {
    serde_json::from_value(value.clone()).map_err(|error| ControlError::Invalid(error.to_string()))
}

/// A member run and the earlier attempt it reruns, when it reruns one.
fn previous_attempt(row: &Row) -> Result<Option<(Uuid, Uuid)>, ControlError> {
    if row["previous_attempt"].is_null() {
        return Ok(None);
    }
    Ok(Some((
        stored_id(&row["run_id"])?,
        stored_id(&row["previous_attempt"])?,
    )))
}
