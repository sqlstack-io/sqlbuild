//! Runs' Recall facts for their `run_failed` events: error-severity audit failures, the failing invocation's error and reported phases.

use std::collections::BTreeMap;

use sqlbuild_core::redaction::main::redact_error_text::redact_error_text;
use uuid::Uuid;

use crate::runs::main::listings::runs_invocations::runs_invocations;
use crate::runs::models::RunAuditFailure;
use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::models::ControlTransaction;
use crate::warehouse_history::_helpers::run_recall::{RunRecallScope, invocation_filter, sqlstate};
use crate::warehouse_history::constants::INVOCATION_PHASE_EVENT;
use crate::warehouse_history::models::RunFailureRecall;

/// Runs read per statement; each adds up to three terms to the invocation filter, under SQLite's expression depth of 1,000.
const RUNS_PER_STATEMENT: usize = 250;

/// Each run's error-severity audit failures, latest invocation error and reported phases, in three statements per chunk.
pub(crate) async fn read_members_failure_recall(
    transaction: ControlTransaction,
    members: &[Uuid],
) -> Result<(ControlTransaction, BTreeMap<Uuid, RunFailureRecall>), ControlError> {
    let (mut transaction, invocations) = runs_invocations(transaction, members).await?;
    let mut recalls: BTreeMap<Uuid, RunFailureRecall> = BTreeMap::new();
    for chunk in members.chunks(RUNS_PER_STATEMENT) {
        let owners: BTreeMap<&str, Uuid> = chunk
            .iter()
            .flat_map(|member| {
                invocations
                    .get(member)
                    .into_iter()
                    .flatten()
                    .map(move |namespace| (namespace.as_str(), *member))
            })
            .collect();
        // A worker's own invocations sit under `worker/<claim>/`, as the filter reads them.
        let owner = |row: &crate::store::types::Row| -> Option<Uuid> {
            let invocation = row["invocation_id"].as_str()?;
            owners.get(invocation).copied().or_else(|| {
                let mut parts = invocation.splitn(3, '/');
                let namespace = format!("{}/{}", parts.next()?, parts.next()?);
                owners.get(namespace.as_str()).copied()
            })
        };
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
            let Some(member) = owner(row) else { continue };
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
        // Newest first, so each run keeps its latest error.
        for row in &errors {
            let Some(member) = owner(row) else { continue };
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
            let (Some(member), Some(phase)) = (owner(row), row["phase"].as_str()) else {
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
