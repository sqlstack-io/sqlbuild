//! Runs' failures: their Recall facts for `run_failed` events, and failed nodes' errors as people read them.

use crate::run_core::runs::types::RunChangeKind;
use std::collections::{BTreeMap, BTreeSet};

use dagnet_core::redaction::main::redact_error_text::redact_error_text;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::authorization::types::PermissionScope;
use dagnet_auth::credentials::main::audit::append_audit::append_audit;
use dagnet_auth::credentials::models::AuditContext;

use crate::run_core::runs::constants::SUPERSEDED_CHILD;
use crate::runs::models::{
    RunAuditFailure, RunChange, RunNodeErrorKey, RunNodeErrorRead, RunNodeFailure,
};
use crate::snapshots::main::reads::read_snapshot_nodes::read_snapshot_nodes;
use crate::warehouse_history::_helpers::run_recall::{invocation_filter, sqlstate};
use crate::warehouse_history::constants::{FAILURE_RUNS_PER_STATEMENT, INVOCATION_PHASE_EVENT};
use crate::warehouse_history::models::RunFailureRecall;
use crate::warehouse_history::types::{FoundFailure, NodeErrorGrant, NodeFailures};
use dagnet_server::evidence::constants::RUNS_PER_STATEMENT;
use dagnet_server::evidence::main::runs_invocations::runs_invocations;
use dagnet_server::evidence::models::RunRecallScope;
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

/// The failures of the granted nodes among `keys`, with each node's project path from its run's snapshot.
pub(crate) async fn read_node_failures(
    transaction: ControlTransaction,
    place: (Uuid, &str),
    (keys, grants): (&[RunNodeErrorKey], &[NodeErrorGrant]),
) -> Result<(ControlTransaction, NodeFailures), ControlError> {
    let granted: Vec<&RunNodeErrorKey> = keys
        .iter()
        .zip(grants)
        .filter_map(|(key, grant)| match grant {
            Ok(_) => Some(key),
            Err(_) => None,
        })
        .collect();
    if granted.is_empty() {
        return Ok((transaction, NodeFailures::new()));
    }
    let (transaction, found) = failure_rows(transaction, place, &granted).await?;
    let (transaction, paths) = node_paths(transaction, &found).await?;
    let failures: NodeFailures = found
        .into_iter()
        .map(|(run_id, snapshot_id, mut failure)| {
            failure.path = paths.get(&(snapshot_id, failure.node_key.clone())).cloned();
            ((run_id, failure.node_key.clone()), failure)
        })
        .collect();
    Ok((transaction, failures))
}

/// Each key's answer in the order asked, audited as `error.read` where granted and `authorization.denied` where not.
pub(crate) async fn audit_node_error_reads(
    mut transaction: ControlTransaction,
    mut context: AuditContext,
    (keys, scopes): (&[RunNodeErrorKey], &[PermissionScope]),
    (grants, found): (Vec<NodeErrorGrant>, &NodeFailures),
) -> Result<(ControlTransaction, Vec<RunNodeErrorRead>), ControlError> {
    let mut reads: Vec<RunNodeErrorRead> = Vec::with_capacity(keys.len());
    for ((key, scope), grant) in keys.iter().zip(scopes).zip(grants) {
        let mut read = RunNodeErrorRead {
            run_id: key.run_id,
            node_key: key.node_key.clone(),
            error: None,
            refusal: None,
            decision_id: None,
        };
        let (event_id, kind, detail): (Uuid, &str, Value) = match grant {
            Ok(role) => {
                read.error = found.get(&(key.run_id, key.node_key.clone())).cloned();
                context.granting_role = role;
                let detail = json!({"run_id": key.run_id, "found": read.error.is_some()});
                (Uuid::now_v7(), "error.read", detail)
            }
            Err((audited, shown)) => {
                let decision_id = Uuid::now_v7();
                context.granting_role = "none".into();
                read.refusal = Some(shown);
                read.decision_id = Some(decision_id);
                let detail =
                    json!({"decision_id": decision_id, "allowed": false, "reason": audited});
                (decision_id, "authorization.denied", detail)
            }
        };
        transaction = append_audit(
            transaction,
            &context,
            (event_id, kind),
            (json!(scope), json!(null), detail),
        )
        .await?;
        reads.push(read);
    }
    Ok((transaction, reads))
}

/// The keys' failures in one statement, each with its run and that run's snapshot.
async fn failure_rows(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
    keys: &[&RunNodeErrorKey],
) -> Result<(ControlTransaction, Vec<FoundFailure>), ControlError> {
    let mut parameters: Vec<Parameter> =
        vec![Parameter::Id(location_id), Parameter::Text(target.into())];
    let mut pairs: Vec<String> = Vec::with_capacity(keys.len());
    for key in keys {
        let at = parameters.len();
        pairs.push(format!("(${},${})", at + 1, at + 2));
        parameters.push(Parameter::Id(key.run_id));
        parameters.push(Parameter::Text(key.node_key.clone()));
    }
    let (transaction, rows) = query(
        transaction,
        &format!(
            "SELECT r.run_id, r.snapshot_id, n.node_key, n.error_code, e.payload FROM sqb_runs r \
             JOIN sqb_run_nodes n ON n.run_id=r.run_id AND n.kind='node' \
             LEFT JOIN recall_events e ON e.storage_id=n.finished_storage_id \
             WHERE r.location_id=$1 AND r.target=$2 AND (r.run_id, n.node_key) IN ({})",
            pairs.join(",")
        ),
        parameters,
    )
    .await?;
    let found: Vec<FoundFailure> = rows.iter().map(found_failure).collect::<Result<_, _>>()?;
    Ok((transaction, found))
}

/// One failure row: its run, snapshot, code and the message, phase and warnings its finish event recorded.
fn found_failure(row: &Row) -> Result<FoundFailure, ControlError> {
    let invalid = |error: serde_json::Error| ControlError::Invalid(error.to_string());
    let ((message, phase), warnings) =
        RunChange::stored(&row["payload"])?.map_or_else(Default::default, RunChange::node_report);
    Ok((
        serde_json::from_value(row["run_id"].clone()).map_err(invalid)?,
        serde_json::from_value(row["snapshot_id"].clone()).map_err(invalid)?,
        RunNodeFailure {
            node_key: row["node_key"].as_str().unwrap_or_default().to_owned(),
            error_code: row["error_code"].as_str().map(str::to_owned),
            message,
            path: None,
            phase,
            warnings,
            url: None,
            logs_url: None,
        },
    ))
}

/// The found nodes' project paths, by snapshot and node, read once per snapshot.
async fn node_paths(
    mut transaction: ControlTransaction,
    found: &[FoundFailure],
) -> Result<(ControlTransaction, BTreeMap<(Uuid, String), String>), ControlError> {
    let mut by_snapshot: BTreeMap<Uuid, BTreeSet<String>> = BTreeMap::new();
    for (_, snapshot_id, failure) in found {
        by_snapshot
            .entry(*snapshot_id)
            .or_default()
            .insert(failure.node_key.clone());
    }
    let mut paths: BTreeMap<(Uuid, String), String> = BTreeMap::new();
    for (snapshot_id, selection) in by_snapshot {
        let nodes;
        (transaction, nodes) = read_snapshot_nodes(transaction, snapshot_id, &selection).await?;
        for (node_key, node) in nodes {
            if let Some(path) = node.definition.get("path").and_then(Value::as_str) {
                paths.insert((snapshot_id, node_key), path.replace('\\', "/"));
            }
        }
    }
    Ok((transaction, paths))
}
