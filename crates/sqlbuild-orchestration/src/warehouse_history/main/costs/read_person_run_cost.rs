//! A run's estimated query cost, with its member runs' for a group run: the latest observation of each resource and warehouse each used.

use uuid::Uuid;

use crate::warehouse_history::_helpers::costs::RUN_COST_SQL;
use crate::warehouse_metadata::models::WarehouseResourceCostRecord;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::evidence::main::begin_run_recall::begin_run_recall;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter};

/// `None` when the run is not in this location and target; empty before any cost was synced.
pub async fn read_person_run_cost(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
    run: (Uuid, &str, Uuid),
    default_role: DefaultRole,
) -> Result<Option<Vec<WarehouseResourceCostRecord>>, ControlError> {
    let Some((transaction, _, _)) = begin_run_recall(
        store,
        credentials,
        run,
        (default_role, None::<crate::authorization::models::Action>),
    )
    .await?
    else {
        return Ok(None);
    };
    let (location_id, target, run_id) = run;
    let (transaction, rows) = query(
        transaction,
        RUN_COST_SQL,
        vec![
            Parameter::Id(location_id),
            Parameter::Text(target.into()),
            Parameter::Id(run_id),
        ],
    )
    .await?;
    commit(transaction).await?;
    rows.into_iter()
        .map(|row| {
            serde_json::from_value(row["record_json"].clone())
                .map_err(|error| ControlError::Invalid(error.to_string()))
        })
        .collect::<Result<_, _>>()
        .map(Some)
}
