//! A restarted location reads the change tokens its last complete reads recorded, so it still skips state tables that haven't changed.

use uuid::Uuid;

use crate::store::errors::ControlError;
use crate::store::main::{commit::commit, query::query};
use crate::store::models::{ControlStore, Parameter, TransactionMode};
use crate::warehouse_metadata::_helpers::ingestion::begin_fenced;
use crate::warehouse_metadata::models::{
    WarehouseHistoryKind, WarehouseScanToken, WarehouseScanTokenRead, WarehouseScanTokenState,
    WarehouseScanTokens, WarehouseStateLocation,
};

/// The change tokens recorded for the location target's state tables; a row of a kind this server doesn't know is left out, so its table is read again.
pub async fn read_scan_tokens(
    store: &ControlStore,
    scope: (Uuid, &str),
    request: &WarehouseScanTokenRead,
) -> Result<WarehouseScanTokens, ControlError> {
    let transaction = begin_fenced(
        store,
        scope,
        (request.session_id, request.generation),
        TransactionMode::Read,
    )
    .await?;
    let (transaction, rows) = query(
        transaction,
        "SELECT state_database, state_schema, kind, token, reconciled, delivered, mirrored \
         FROM sqb_warehouse_scan_tokens WHERE location_id=$1 AND target=$2 \
         ORDER BY state_database, state_schema, kind",
        vec![Parameter::Id(scope.0), Parameter::Text(scope.1.into())],
    )
    .await?;
    commit(transaction).await?;
    let flag =
        |value: &serde_json::Value| value.as_bool().unwrap_or_else(|| value.as_i64() == Some(1));
    let tokens = rows
        .iter()
        .filter_map(|row| {
            let kind = WarehouseHistoryKind::ALL
                .into_iter()
                .find(|kind| Some(kind.as_str()) == row["kind"].as_str())?;
            Some(WarehouseScanToken {
                location: WarehouseStateLocation {
                    database: row["state_database"]
                        .as_str()
                        .filter(|database| !database.is_empty())
                        .map(str::to_owned),
                    schema: row["state_schema"].as_str()?.to_owned(),
                },
                kind,
                recorded: WarehouseScanTokenState {
                    token: row["token"].as_str()?.to_owned(),
                    reconciled: flag(&row["reconciled"]),
                    delivered: flag(&row["delivered"]),
                    mirrored: row["mirrored"].as_u64(),
                },
            })
        })
        .collect();
    Ok(WarehouseScanTokens { tokens })
}
