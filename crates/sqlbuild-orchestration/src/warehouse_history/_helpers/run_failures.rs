//! Runs' failures: their Recall facts for `run_failed` events, and failed nodes' errors as people read them.

use std::collections::{BTreeMap, BTreeSet};

use dagnet_core::redaction::main::redact_error_text::redact_error_text;
use uuid::Uuid;

use crate::runs::models::RunAuditFailure;
use crate::warehouse_history::_helpers::run_recall::{invocation_filter, sqlstate};
use crate::warehouse_history::constants::{FAILURE_RUNS_PER_STATEMENT, INVOCATION_PHASE_EVENT};
use crate::warehouse_history::models::RunFailureRecall;
use dagnet_server::evidence::constants::RUNS_PER_STATEMENT;
use dagnet_server::evidence::main::runs_invocations::runs_invocations;
use dagnet_server::evidence::models::RunRecallScope;
use dagnet_server::runs::constants::SUPERSEDED_CHILD;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use dagnet_store::store::types::Row;

/// Each run with itself and its current group members, ordered by run ID as one run's read lists them.
pub(crate) async fn read_group_members(
    mut transaction: ControlTransaction,
    run_ids: &[Uuid],
) -> Result<(ControlTransaction, BTreeMap<Uuid, BTreeSet<Uuid>>), ControlError> {
    let parse = |value: &serde_json::Value| {
        Uuid::parse_str(value.as_str().unwrap_or_default())
            .map_err(|error| ControlError::Schema(format!("stored run ID: {error}")))
    };
    let mut members: BTreeMap<Uuid, BTreeSet<Uuid>> = run_ids
        .iter()
        .map(|run_id| (*run_id, BTreeSet::from([*run_id])))
        .collect();
    for chunk in run_ids.chunks(RUNS_PER_STATEMENT) {
        let placeholders: Vec<String> =
            (1..=chunk.len()).map(|index| format!("${index}")).collect();
        let children;
        (transaction, children) = query(
            transaction,
            &format!(
                "SELECT r.run_id, r.parent_run_id FROM sqb_runs r \
                 WHERE r.parent_run_id IN ({}) AND NOT {SUPERSEDED_CHILD}",
                placeholders.join(", ")
            ),
            chunk.iter().copied().map(Parameter::Id).collect(),
        )
        .await?;
        for child in children {
            members
                .entry(parse(&child["parent_run_id"])?)
                .or_default()
                .insert(parse(&child["run_id"])?);
        }
    }
    Ok((transaction, members))
}

/// Each run's error-severity audit failures, latest invocation error (errors are read newest first) and reported phases, in three statements per chunk.
pub(crate) async fn read_members_failure_recall(
    transaction: ControlTransaction,
    members: &[Uuid],
) -> Result<(ControlTransaction, BTreeMap<Uuid, RunFailureRecall>), ControlError> {
    let (mut transaction, invocations) = runs_invocations(transaction, members).await?;
    let mut recalls: BTreeMap<Uuid, RunFailureRecall> = BTreeMap::new();
    for chunk in members.chunks(FAILURE_RUNS_PER_STATEMENT) {
        let mut owners: BTreeMap<&str, Uuid> = BTreeMap::new();
        for member in chunk {
            for namespace in invocations.get(member).into_iter().flatten() {
                owners.insert(namespace.as_str(), *member);
            }
        }
        let scope =
            RunRecallScope::of_invocations(owners.keys().map(|&name| name.to_owned()).collect());
        let (filter, parameters) = invocation_filter(&scope, 1);
        let audits;
        (transaction, audits) = query(
            transaction,
            &format!(
                "SELECT invocation_id, audit_name, attached_target_kind, attached_target_name, violation_count, \
                 execution_error FROM audit_results WHERE {filter} AND outcome='error' AND ignored=0 ORDER BY audit_name"
            ),
            parameters.clone(),
        )
        .await?;
        for row in &audits {
            let Some(member) = owner(&owners, row) else {
                continue;
            };
            let recall = recalls.entry(member).or_default();
            recall.audit_count += 1;
            let text = |column: &str| row[column].as_str().map(str::to_owned);
            let message = text("execution_error").map(|error| redact_error_text(&error));
            recall.audits.push(RunAuditFailure {
                name: text("audit_name").unwrap_or_default(),
                node_key: text("attached_target_kind")
                    .zip(text("attached_target_name"))
                    .map(|(kind, name)| format!("{kind}:{name}")),
                sqlstate: message.as_deref().and_then(sqlstate),
                message,
                failing_rows: row["violation_count"].as_i64(),
            });
        }
        let errors;
        (transaction, errors) = query(
            transaction,
            &format!(
                "SELECT invocation_id, error_type, error_message FROM invocations \
                 WHERE {filter} AND error_message IS NOT NULL ORDER BY ended_at DESC"
            ),
            parameters.clone(),
        )
        .await?;
        for row in &errors {
            let Some(member) = owner(&owners, row) else {
                continue;
            };
            recalls
                .entry(member)
                .or_default()
                .invocation_error
                .get_or_insert_with(|| {
                    (
                        row["error_type"].as_str().map(str::to_owned),
                        row["error_message"].as_str().map(redact_error_text),
                    )
                });
        }
        let phases;
        (transaction, phases) = query(
            transaction,
            &format!(
                "SELECT DISTINCT invocation_id, payload->>'phase' AS phase FROM recall_events \
                 WHERE {filter} AND event_type='{INVOCATION_PHASE_EVENT}'"
            ),
            parameters,
        )
        .await?;
        for row in &phases {
            let (Some(member), Some(phase)) = (owner(&owners, row), row["phase"].as_str()) else {
                continue;
            };
            recalls
                .entry(member)
                .or_default()
                .phases
                .insert(phase.to_owned());
        }
    }
    Ok((transaction, recalls))
}

/// The run a Recall row belongs to: by its exact namespace, or by `worker/<claim>` for a worker's own invocations beneath it.
fn owner(owners: &BTreeMap<&str, Uuid>, row: &Row) -> Option<Uuid> {
    let invocation = row["invocation_id"].as_str()?;
    if let Some(member) = owners.get(invocation) {
        return Some(*member);
    }
    let mut parts = invocation.splitn(3, '/');
    let namespace = format!("{}/{}", parts.next()?, parts.next()?);
    owners.get(namespace.as_str()).copied()
}
