//! A person sees the warehouses a run connects with only with view on every current node, like its nodes.

use uuid::Uuid;

use crate::run_core::runs::constants::SUPERSEDED_CHILD;
use crate::run_core::runs::models::RunKind;
use crate::runs::_helpers::lifecycle::warehouses::requests_warehouses;
use crate::runs::models::RunRequest;
use crate::snapshots::models::EffectiveWarehouse;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::access::main::row_in_target::row_in_target;
use dagnet_server::access::models::TargetRow;
use dagnet_server::api::models::DefaultRole;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter};
use dagnet_store::store::types::Row;

fn request_of(row: &Row) -> Result<RunRequest, ControlError> {
    serde_json::from_value(row["request_json"].clone())
        .map_err(|error| ControlError::Schema(format!("stored run request: {error}")))
}

/// `None` when the run is not in this location and target; a group run lists its current members' warehouses, each as its own version set them, or before it has any, the target's `build` warehouse.
pub async fn list_person_run_warehouses(
    store: &ControlStore,
    (context, credentials): (&AuditContext, Uuid),
    (location_id, target, run_id): (Uuid, &str, Uuid),
    default_role: DefaultRole,
) -> Result<Option<Vec<EffectiveWarehouse>>, ControlError> {
    let Some(transaction) = row_in_target::<crate::authorization::models::Action>(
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
        "SELECT request_json FROM {prefix}runs WHERE run_id=$1",
        vec![Parameter::Id(run_id)],
    )
    .await?;
    let run: RunRequest = request_of(
        rows.first()
            .ok_or_else(|| ControlError::Schema(format!("run {run_id} is missing")))?,
    )?;
    let (transaction, requests) = if run.kind == RunKind::JobGroup {
        let (transaction, members) = query(
            transaction,
            &format!(
                "SELECT r.request_json FROM {{prefix}}runs r WHERE r.parent_run_id=$1 AND NOT {SUPERSEDED_CHILD} \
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
    let (transaction, warehouses) = requests_warehouses(transaction, &requests).await?;
    commit(transaction).await?;
    Ok(Some(warehouses))
}
