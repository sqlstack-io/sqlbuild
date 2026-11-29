//! A person sees the warehouses a run connects with only with view on every current node, like its nodes.

use uuid::Uuid;

use crate::authorization::main::decisions::row_in_target::row_in_target;
use crate::credentials::models::{AuditContext, DefaultRole};
use crate::runs::_helpers::lifecycle::warehouses::run_warehouses;
use crate::runs::constants::SUPERSEDED_CHILD;
use crate::runs::models::{RunKind, RunRequest};
use crate::snapshots::constants::CONNECTION_DOCUMENT;
use crate::snapshots::main::reads::read_snapshot_documents::read_snapshot_documents;
use crate::snapshots::models::{ConnectionDetails, EffectiveWarehouse};
use crate::store::errors::ControlError;
use crate::store::main::{commit::commit, query::query};
use crate::store::models::{ControlStore, Parameter, TargetRow};
use crate::store::types::Row;

fn request_of(row: &Row) -> Result<RunRequest, ControlError> {
    serde_json::from_value(row["request_json"].clone())
        .map_err(|error| ControlError::Schema(format!("stored run request: {error}")))
}

/// `None` when the run is not in this location and target; a group run lists its current members' warehouses, or before it has any, the target's `build` warehouse.
pub async fn list_person_run_warehouses(
    store: &ControlStore,
    (context, credentials): (&AuditContext, Uuid),
    (location_id, target, run_id): (Uuid, &str, Uuid),
    default_role: DefaultRole,
) -> Result<Option<Vec<EffectiveWarehouse>>, ControlError> {
    let Some(transaction) = row_in_target(
        store,
        (context, credentials),
        ((location_id, target), TargetRow::Run(run_id)),
        default_role,
    )
    .await?
    else {
        return Ok(None);
    };
    let (transaction, rows) = query(
        transaction,
        "SELECT request_json FROM sqb_runs WHERE run_id=$1",
        vec![Parameter::Id(run_id)],
    )
    .await?;
    let run: RunRequest = request_of(
        rows.first()
            .ok_or_else(|| ControlError::Schema(format!("run {run_id} is missing")))?,
    )?;
    let (transaction, requests) = if run.kind == RunKind::Group {
        let (transaction, members) = query(
            transaction,
            &format!(
                "SELECT r.request_json FROM sqb_runs r WHERE r.parent_run_id=$1 AND NOT {SUPERSEDED_CHILD} \
                 ORDER BY r.queued_at, r.run_id"
            ),
            vec![Parameter::Id(run_id)],
        )
        .await?;
        let mut members: Vec<RunRequest> =
            members.iter().map(request_of).collect::<Result<_, _>>()?;
        if members.is_empty() {
            members.push(run.clone());
        }
        (transaction, members)
    } else {
        (transaction, vec![run.clone()])
    };
    let (transaction, documents) =
        read_snapshot_documents(transaction, run.snapshot_id, Some(&[CONNECTION_DOCUMENT])).await?;
    let connection: Option<ConnectionDetails> = documents
        .get(CONNECTION_DOCUMENT)
        .map(|document| {
            serde_json::from_value(document.clone())
                .map_err(|error| ControlError::Schema(format!("connection document: {error}")))
        })
        .transpose()?;
    commit(transaction).await?;
    Ok(Some(run_warehouses(&requests, connection.as_ref())))
}
