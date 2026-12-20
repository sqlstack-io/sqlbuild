//! Validate and publish frozen requests inside the caller's audit transaction.

use std::collections::BTreeSet;

use serde_json::{Value, json};
use uuid::Uuid;

use crate::runs::_helpers::lifecycle::queued::stored_request;
use crate::runs::main::requests::queue_run::queue_run;
use crate::runs::models::{RunCommand, RunRequest};
use crate::snapshots::constants::SOURCE_KEY_PREFIX;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// Check the original authored request before reading mutable publication pointers or outcomes.
pub(crate) async fn request_retry(
    transaction: ControlTransaction,
    context: &AuditContext,
    (run_id, request): (Uuid, &serde_json::Value),
) -> Result<(ControlTransaction, bool), ControlError> {
    let (transaction, previous) = query(
        transaction,
        "SELECT authored_json FROM sqb_runs WHERE run_id=$1",
        vec![Parameter::Id(run_id)],
    )
    .await?;
    let Some(previous) = previous.first() else {
        return Ok((transaction, false));
    };
    if current_spelling(previous["authored_json"].clone())
        != json!({"actor": context.actor, "request": request})
    {
        return Err(ControlError::Invalid(
            "run ID already has different request content".into(),
        ));
    }
    Ok((transaction, true))
}

/// A stored authored request as this release writes it; member retries stored before the `job_group` rename say `group_run_id`.
fn current_spelling(mut authored: Value) -> Value {
    if let Some(request) = authored.get_mut("request").and_then(Value::as_object_mut)
        && let Some(group_run_id) = request.remove("group_run_id")
    {
        request.insert("job_group_run_id".into(), group_run_id);
    }
    authored
}

/// Keep who asked for a manual run and exactly what they sent, for retries of the same run ID.
pub(crate) async fn record_authored(
    transaction: ControlTransaction,
    context: &AuditContext,
    (run_id, request): (Uuid, &serde_json::Value),
) -> Result<ControlTransaction, ControlError> {
    let (transaction, _) = query(
        transaction,
        "UPDATE sqb_runs SET authored_json=$1 WHERE run_id=$2",
        vec![
            Parameter::Json(json!({"actor": context.actor, "request": request})),
            Parameter::Id(run_id),
        ],
    )
    .await?;
    Ok(transaction)
}

/// Publishes `request` once. Refused without an actor, without a selection, or with a write set outside it; a janitor selects nothing, and a group run whose members rerun failed audits alone may select no node of its own.
pub(crate) async fn publish_request(
    transaction: ControlTransaction,
    request: &RunRequest,
) -> Result<(ControlTransaction, bool), ControlError> {
    let janitor: bool = request.command == RunCommand::Janitor;
    let selects_nothing = request.selection.is_empty() && request.member_audits.is_empty();
    if request.requested_by.trim().is_empty()
        || selects_nothing != janitor
        || (!janitor
            && request
                .write_set
                .iter()
                .any(|key| !request.selection.contains(key) && !key.starts_with(SOURCE_KEY_PREFIX)))
    {
        return Err(ControlError::Invalid(
            "run needs an actor, selection and a write set within it or its loaded sources; \
             a janitor run selects nothing"
                .into(),
        ));
    }
    let (transaction, previous) = query(
        transaction,
        "SELECT request_json FROM sqb_runs WHERE run_id=$1",
        vec![Parameter::Id(request.run_id)],
    )
    .await?;
    if let Some(previous) = previous.first() {
        if previous.get("request_json") != Some(&stored_request(request)) {
            return Err(ControlError::Invalid(
                "run ID already has different request content".into(),
            ));
        }
        return Ok((transaction, false));
    }
    if request.parent_run_id.is_some() {
        return Err(ControlError::Invalid(
            "group children are created atomically with their pinned parent".into(),
        ));
    }
    let (transaction, nodes) = query(
        transaction,
        "SELECT node_key FROM sqb_snapshot_nodes WHERE snapshot_id=$1 AND EXISTS \
         (SELECT 1 FROM sqb_snapshots WHERE snapshot_id=$1 AND location_id=$2 AND target=$3 \
         AND image_id IS NOT DISTINCT FROM $4)",
        vec![
            Parameter::Id(request.snapshot_id),
            Parameter::Id(request.location_id),
            Parameter::Text(request.target.clone()),
            Parameter::OptionalText(request.image_id.clone()),
        ],
    )
    .await?;
    let keys: BTreeSet<&str> = nodes
        .iter()
        .filter_map(|row| row.get("node_key").and_then(serde_json::Value::as_str))
        .collect();
    if keys.is_empty()
        || request
            .selection
            .iter()
            .chain(janitor.then_some(&request.write_set).into_iter().flatten())
            .any(|key| !keys.contains(key.as_str()))
    {
        return Err(ControlError::Invalid(
            "run selection or image does not match the pinned location and target snapshot".into(),
        ));
    }
    Ok((queue_run(transaction, request).await?, true))
}
