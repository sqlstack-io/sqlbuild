//! The durable mirror, not a separately persisted cursor, owns incremental progress.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::warehouse_metadata::_helpers::ingestion::begin_fenced;
use crate::warehouse_metadata::models::{WarehouseHistoryKind, WarehouseWatermarkRead};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{Parameter, TransactionMode};

pub async fn read_watermark(
    store: &dagnet_store::store::models::ControlStore,
    scope: (Uuid, &str),
    request: &WarehouseWatermarkRead,
) -> Result<Option<DateTime<Utc>>, ControlError> {
    let transaction = begin_fenced(
        store,
        scope,
        (request.session_id, request.generation),
        TransactionMode::Read,
    )
    .await?;
    if matches!(
        request.kind,
        WarehouseHistoryKind::Catalog | WarehouseHistoryKind::Statistics
    ) {
        return Err(ControlError::Invalid(
            "catalog and statistics observations do not support timestamp watermarks".into(),
        ));
    }
    let table = request.kind.mirror_table();
    let mut parameters = vec![
        Parameter::Id(scope.0),
        Parameter::Text(scope.1.into()),
        Parameter::Text(request.location.schema.clone()),
    ];
    let database = match &request.location.database {
        Some(database) => {
            parameters.push(Parameter::Text(database.clone()));
            "state_database=$4"
        }
        None => "state_database IS NULL",
    };
    let (transaction, rows) = query(transaction,
        &format!("SELECT MAX(observed_at) AS watermark FROM {table} WHERE location_id=$1 AND target=$2 AND state_schema=$3 \
            AND {database}"), parameters).await?;
    let watermark = serde_json::from_value(rows[0]["watermark"].clone())
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    commit(transaction).await?;
    Ok(watermark)
}
