//! Namespace Recall facts and validate artifact ownership before publication.

use std::collections::{BTreeMap, BTreeSet};

use dagnet_core::digest::main::sha256_hex::sha256_hex;
use sqlbuild_recall::records::models::{RecallRow, RecallValue, RowEnvelope};
use sqlbuild_recall::schema::models::Table;
use sqlbuild_recall::store::models::InsertOutcome;

use crate::run_output::models::RecallRecord;
use crate::runs::constants::{NAMESPACED_ID_HEX, WORKER_HOST_COMMAND};
use crate::runs::models::RunCommand;
use crate::store_recall::main::append_worker_records::append_worker_records;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// Recall statement projections join correlations globally, not only by invocation, so each ID is namespaced by its invocation. A 128-bit digest of the pair keeps it unique without storing the invocation in every ID column. A header or heartbeat naming the worker process's own command names the run's `command` instead, so a scheduled build is found as a build.
pub(crate) fn claim_record(
    (envelope, command): (&RowEnvelope, RunCommand),
    record: &RecallRecord,
) -> Result<RecallRow, ControlError> {
    let mut values = record.values.clone();
    if matches!(record.table, Table::Invocations | Table::Heartbeats)
        && values.get("command") == Some(&RecallValue::Text(WORKER_HOST_COMMAND.into()))
    {
        values.insert("command".into(), RecallValue::Text(command.as_str().into()));
        values.insert("subcommand".into(), RecallValue::Null);
    }
    for name in [
        "event_id",
        "run_id",
        "resource_id",
        "resource_attempt_id",
        "operation_id",
        "statement_id",
    ] {
        if let Some(RecallValue::Text(id)) = values.get_mut(name) {
            let namespaced: String = serde_json::json!([envelope.invocation_id, id]).to_string();
            *id = sha256_hex(namespaced.as_bytes())[..NAMESPACED_ID_HEX].to_owned();
        }
    }
    match record.table {
        Table::Meta | Table::Conflicts | Table::ServerRequests => {
            return Err(ControlError::Invalid(
                "Recall store metadata and server requests are server-owned".into(),
            ));
        }
        Table::Artifacts => {
            let Some(RecallValue::Blob(content)) = values.get("content") else {
                return Err(ControlError::Invalid(
                    "Recall artifact content must be bytes".into(),
                ));
            };
            if values.get("digest")
                != Some(&RecallValue::Text(format!(
                    "sha256:{}",
                    sha256_hex(content)
                )))
                || values.get("size") != Some(&RecallValue::Integer(content.len() as i64))
            {
                return Err(ControlError::Invalid(
                    "Recall artifact digest or size differs from its bytes".into(),
                ));
            }
        }
        _ => {}
    }
    RecallRow::from_values(envelope, record.table, &values)
        .map_err(|error| ControlError::Invalid(error.to_string()))
}

pub(crate) async fn append_records(
    mut transaction: ControlTransaction,
    envelope: &RowEnvelope,
    rows: &[RecallRow],
) -> Result<(ControlTransaction, InsertOutcome), ControlError> {
    let mut result = InsertOutcome::default();
    let mut delivered: BTreeMap<Table, u64> = BTreeMap::new();
    let mut missing: BTreeSet<String> = BTreeSet::new();
    for row in rows {
        if row.table == Table::ArtifactRefs
            && !rows.iter().any(|candidate| {
                candidate.table == Table::Artifacts
                    && candidate.value("digest") == row.value("digest")
            })
        {
            let Some(RecallValue::Text(digest)) = row.value("digest") else {
                return Err(ControlError::Invalid(
                    "Recall artifact digest must be text".into(),
                ));
            };
            missing.insert(digest.clone());
        }
    }
    if !missing.is_empty() {
        let count = missing.len();
        let names = (2..=count + 1)
            .map(|index| format!("${index}"))
            .collect::<Vec<_>>()
            .join(",");
        let mut parameters = vec![Parameter::Text(envelope.invocation_id.clone())];
        parameters.extend(missing.into_iter().map(Parameter::Text));
        let references;
        (transaction, references) = query(transaction,
            &format!("SELECT DISTINCT digest FROM recall_artifact_refs WHERE invocation_id=$1 AND digest IN ({names})"), parameters).await?;
        if references.len() != count {
            return Err(ControlError::Invalid(
                "Recall artifact reference has no invocation-owned content".into(),
            ));
        }
    }
    let (transaction, outcomes) = append_worker_records(transaction, envelope, rows).await?;
    for (row, outcome) in rows.iter().zip(outcomes) {
        if let Some(conflict) = outcome.conflict {
            result.conflicts.push(conflict);
        } else {
            *delivered.entry(row.table).or_insert(0) += 1;
        }
    }
    result.delivered = delivered.into_iter().collect();
    Ok((transaction, result))
}
