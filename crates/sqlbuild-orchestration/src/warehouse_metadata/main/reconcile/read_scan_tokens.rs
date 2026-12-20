//! A restarted location reads the change tokens its last complete reads recorded, so it still skips state tables that haven't changed.

use uuid::Uuid;

use crate::warehouse_metadata::_helpers::ingestion::begin_fenced;
use crate::warehouse_metadata::_helpers::mirror_pages::scan_token;
use crate::warehouse_metadata::models::{
    WarehouseScanToken, WarehouseScanTokenRead, WarehouseScanTokens,
};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter, TransactionMode};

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
    let tokens: Vec<WarehouseScanToken> = rows.iter().filter_map(scan_token).collect();
    Ok(WarehouseScanTokens { tokens })
}
