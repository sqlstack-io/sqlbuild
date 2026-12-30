//! Check reads over the audit-result mirror, keyed by binding key on its own index.

use dagnet_core::redaction::main::redact_error_text::redact_error_text;
use std::collections::{BTreeSet, HashMap};

use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::authorization::models::Action;
use crate::authorization::types::PermissionScope;
use crate::warehouse_history::models::CheckEvidence;
use crate::warehouse_metadata::models::WarehouseAuditRecord;
use dagnet_auth::access::main::decisions::authorize_person::authorize_person;
use dagnet_auth::credentials::main::audit::append_audit::append_audit;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::DefaultRole;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::main::query_records::query_records;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// The newest result of every check in target `$2` of location `$1`, by audit name and binding key, and every result without a binding key. Each check's binding key is found by stepping through the binding index, and its newest result by one probe there, so the read costs the same however many results each check has.
pub(crate) const LATEST_CHECK_RESULTS: &str = "WITH RECURSIVE checks(binding_key) AS (\
    SELECT (SELECT binding_key FROM sqb_warehouse_audit_results WHERE location_id=$1 AND target=$2 \
      AND binding_key IS NOT NULL ORDER BY binding_key LIMIT 1) \
    UNION ALL SELECT (SELECT r.binding_key FROM sqb_warehouse_audit_results r WHERE r.location_id=$1 \
      AND r.target=$2 AND r.binding_key>c.binding_key ORDER BY r.binding_key LIMIT 1) \
    FROM checks c WHERE c.binding_key IS NOT NULL) \
  SELECT event_id,record,ignored FROM (\
    SELECT a.event_id,a.record_json AS record,a.ignored,a.audit_name,a.binding_key FROM checks c \
    JOIN sqb_warehouse_audit_results a ON a.event_id=(SELECT n.event_id FROM sqb_warehouse_audit_results n \
      WHERE n.location_id=$1 AND n.target=$2 AND n.binding_key=c.binding_key \
      ORDER BY n.observed_at DESC,n.event_id DESC LIMIT 1) \
    UNION ALL SELECT event_id,record_json,ignored,audit_name,binding_key FROM sqb_warehouse_audit_results \
    WHERE location_id=$1 AND target=$2 AND binding_key IS NULL) latest \
  ORDER BY audit_name,binding_key";

/// The outcomes of each check's newest `$3` results in target `$2` of location `$1`, oldest first, by binding key, on SQLite. Each check's oldest wanted result is found by one probe of the binding index, and its results from there by one range of it. The cutoffs are materialized and joined first, with `CROSS JOIN` holding SQLite to that order: otherwise SQLite walks every result and probes for each one.
const RECENT_OUTCOME_ROWS_SQLITE: &str = "WITH RECURSIVE checks(binding_key) AS (\
    SELECT (SELECT binding_key FROM sqb_warehouse_audit_results WHERE location_id=$1 AND target=$2 \
      AND binding_key IS NOT NULL ORDER BY binding_key LIMIT 1) \
    UNION ALL SELECT (SELECT r.binding_key FROM sqb_warehouse_audit_results r WHERE r.location_id=$1 \
      AND r.target=$2 AND r.binding_key>c.binding_key ORDER BY r.binding_key LIMIT 1) \
    FROM checks c WHERE c.binding_key IS NOT NULL), \
  oldest(binding_key,event_id) AS MATERIALIZED (SELECT c.binding_key,COALESCE(\
    (SELECT n.event_id FROM sqb_warehouse_audit_results n WHERE n.location_id=$1 AND n.target=$2 \
      AND n.binding_key=c.binding_key ORDER BY n.observed_at DESC,n.event_id DESC LIMIT 1 OFFSET $3-1), \
    (SELECT n.event_id FROM sqb_warehouse_audit_results n WHERE n.location_id=$1 AND n.target=$2 \
      AND n.binding_key=c.binding_key ORDER BY n.observed_at,n.event_id LIMIT 1)) \
    FROM checks c WHERE c.binding_key IS NOT NULL) \
  SELECT r.binding_key,r.outcome FROM oldest o CROSS JOIN sqb_warehouse_audit_results cut \
  CROSS JOIN sqb_warehouse_audit_results r WHERE cut.event_id=o.event_id AND r.location_id=$1 \
    AND r.target=$2 AND r.binding_key=o.binding_key \
    AND (r.observed_at,r.event_id)>=(cut.observed_at,cut.event_id) \
  ORDER BY r.binding_key,r.observed_at,r.event_id";

/// The same outcomes on PostgreSQL, where each check's newest `$3` results are one `LATERAL` range of the binding index.
const RECENT_OUTCOME_ROWS_POSTGRES: &str = "WITH RECURSIVE checks(binding_key) AS (\
    SELECT (SELECT binding_key FROM sqb_warehouse_audit_results WHERE location_id=$1 AND target=$2 \
      AND binding_key IS NOT NULL ORDER BY binding_key LIMIT 1) \
    UNION ALL SELECT (SELECT r.binding_key FROM sqb_warehouse_audit_results r WHERE r.location_id=$1 \
      AND r.target=$2 AND r.binding_key>c.binding_key ORDER BY r.binding_key LIMIT 1) \
    FROM checks c WHERE c.binding_key IS NOT NULL) \
  SELECT c.binding_key,n.outcome FROM checks c CROSS JOIN LATERAL (\
    SELECT r.outcome,r.observed_at,r.event_id FROM sqb_warehouse_audit_results r WHERE r.location_id=$1 \
      AND r.target=$2 AND r.binding_key=c.binding_key ORDER BY r.observed_at DESC,r.event_id DESC LIMIT $3) n \
  WHERE c.binding_key IS NOT NULL ORDER BY c.binding_key,n.observed_at,n.event_id";

/// The recent-outcomes read for the store's backend.
pub(crate) fn recent_outcome_rows(postgres: bool) -> &'static str {
    if postgres {
        RECENT_OUTCOME_ROWS_POSTGRES
    } else {
        RECENT_OUTCOME_ROWS_SQLITE
    }
}

#[derive(Deserialize)]
pub(crate) struct AuditRow {
    pub(crate) event_id: Uuid,
    pub(crate) record: WarehouseAuditRecord,
    /// An error-severity failure its build let through.
    pub(crate) ignored: bool,
}

/// The newest result of every check in the target.
pub(crate) async fn latest_results(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
) -> Result<(ControlTransaction, Vec<AuditRow>), ControlError> {
    query_records(
        transaction,
        LATEST_CHECK_RESULTS,
        vec![Parameter::Id(location_id), Parameter::Text(target.into())],
    )
    .await
}

/// The outcomes of each check's newest `limit` results, oldest first, by binding key.
pub(crate) async fn recent_outcomes(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
    limit: i64,
) -> Result<(ControlTransaction, HashMap<String, Vec<String>>), ControlError> {
    let sql = recent_outcome_rows(transaction.is_postgres());
    let (transaction, rows) = query(
        transaction,
        sql,
        vec![
            Parameter::Id(location_id),
            Parameter::Text(target.into()),
            Parameter::Integer(limit),
        ],
    )
    .await?;
    let mut outcomes: HashMap<String, Vec<String>> = HashMap::new();
    for row in rows {
        if let (Some(key), Some(outcome)) = (row["binding_key"].as_str(), row["outcome"].as_str()) {
            outcomes
                .entry(key.to_owned())
                .or_default()
                .push(outcome.to_owned());
        }
    }
    Ok((transaction, outcomes))
}

/// One result of one check.
pub(crate) async fn check_result(
    transaction: ControlTransaction,
    (location_id, target, binding_key): (Uuid, &str, &str),
    event_id: Uuid,
) -> Result<(ControlTransaction, Option<AuditRow>), ControlError> {
    let (transaction, mut rows) = query_records(
        transaction,
        "SELECT event_id,record_json AS record,ignored FROM sqb_warehouse_audit_results \
         WHERE location_id=$1 AND target=$2 AND binding_key=$3 AND event_id=$4",
        vec![
            Parameter::Id(location_id),
            Parameter::Text(target.into()),
            Parameter::Text(binding_key.into()),
            Parameter::Id(event_id),
        ],
    )
    .await?;
    Ok((transaction, rows.pop()))
}

/// Stored evidence rows as columns in sorted key order and aligned cells.
pub(crate) fn evidence(row: AuditRow) -> Result<CheckEvidence, ControlError> {
    let (columns, rows) = evidence_table(row.record.evidence_json.as_deref())?;
    Ok(CheckEvidence {
        event_id: row.event_id,
        binding_key: row.record.binding_key,
        columns,
        rows,
        truncated: row.record.evidence_truncated,
        execution_error: row.record.execution_error.as_deref().map(redact_error_text),
    })
}

/// A JSON array of evidence rows as every key in sorted order and each row's cells aligned to them; a row without a key holds null there.
pub(crate) fn evidence_table(
    text: Option<&str>,
) -> Result<(Vec<String>, Vec<Vec<serde_json::Value>>), ControlError> {
    let objects: Vec<serde_json::Map<String, serde_json::Value>> = text
        .map(serde_json::from_str)
        .transpose()
        .map_err(|_| {
            ControlError::Schema("stored check evidence is not an array of objects".into())
        })?
        .unwrap_or_default();
    let columns: Vec<String> = objects
        .iter()
        .flat_map(|object| object.keys().cloned())
        .collect::<BTreeSet<String>>()
        .into_iter()
        .collect();
    let rows: Vec<Vec<serde_json::Value>> = objects
        .iter()
        .map(|object| aligned_cells(object, &columns))
        .collect();
    Ok((columns, rows))
}

/// One evidence row's cells in `columns` order, null where it has no such key.
fn aligned_cells(
    object: &serde_json::Map<String, serde_json::Value>,
    columns: &[String],
) -> Vec<serde_json::Value> {
    columns
        .iter()
        .map(|column| object.get(column).cloned().unwrap_or_default())
        .collect()
}

/// Authorizes `action` on the row's check, projects the row, and audits the read before commit.
pub(crate) async fn sensitive_check_read<T>(
    (transaction, credentials): (ControlTransaction, (&AuditContext, Uuid)),
    (location_id, target, binding_key): (Uuid, &str, &str),
    (row, action, audit_action): (Option<AuditRow>, Action, &str),
    project: impl FnOnce(AuditRow) -> Result<T, ControlError>,
) -> Result<Option<T>, ControlError> {
    let attached = row
        .as_ref()
        .and_then(|row| row.record.attached_target_name.as_deref());
    let (transaction, scope) =
        check_scope(transaction, (location_id, target, attached), action).await?;
    let (transaction, context) =
        authorize_person(transaction, credentials, &scope, DefaultRole::None).await?;
    let event_id = row.as_ref().map(|row| row.event_id);
    let result = row.map(project).transpose()?;
    let transaction = append_audit(
        transaction,
        &context,
        (Uuid::now_v7(), audit_action),
        (
            json!(scope),
            json!(null),
            json!({"binding_key": binding_key, "event_id": event_id, "found": result.is_some()}),
        ),
    )
    .await?;
    commit(transaction).await?;
    Ok(result)
}

/// The check's own node when the current snapshot has it, otherwise every current node.
async fn check_scope(
    transaction: ControlTransaction,
    (location_id, target, attached): (Uuid, &str, Option<&str>),
    action: Action,
) -> Result<(ControlTransaction, PermissionScope), ControlError> {
    let (transaction, rows) = query(transaction,
        "SELECT n.node_key FROM sqb_snapshot_nodes n JOIN sqb_current_snapshots c ON c.snapshot_id=n.snapshot_id \
         WHERE c.location_id=$1 AND c.target=$2",
        vec![Parameter::Id(location_id), Parameter::Text(target.into())]).await?;
    let mut nodes: BTreeSet<String> = rows
        .iter()
        .filter_map(|row| row["node_key"].as_str().map(str::to_owned))
        .collect();
    if let Some(attached) = attached.filter(|attached| nodes.contains(*attached)) {
        nodes = [attached.to_owned()].into();
    }
    Ok((
        transaction,
        PermissionScope {
            action,
            location_id: Some(location_id),
            target: Some(target.into()),
            nodes,
        },
    ))
}
