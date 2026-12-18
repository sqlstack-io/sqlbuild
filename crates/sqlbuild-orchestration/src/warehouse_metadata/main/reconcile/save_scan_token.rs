//! After a complete read of a state table, its location records the table's change token on the server.

use uuid::Uuid;

use crate::warehouse_metadata::_helpers::ingestion::begin_ingestion;
use crate::warehouse_metadata::models::{WarehouseScanTokenSave, WarehouseSyncResponse};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, NullKind, Parameter};

/// Record or forget one state table's change token; a location without a database stores `''` as its database, so the key stays unique.
pub async fn save_scan_token(
    store: &ControlStore,
    scope: (Uuid, &str),
    request: &WarehouseScanTokenSave,
) -> Result<WarehouseSyncResponse, ControlError> {
    if request.generation < 1 || request.location.schema.trim().is_empty() {
        return Err(ControlError::Invalid(
            "a scan token needs a positive generation and a state schema".into(),
        ));
    }
    let transaction =
        begin_ingestion(store, scope, (request.session_id, request.generation)).await?;
    let mut parameters = vec![
        Parameter::Id(scope.0),
        Parameter::Text(scope.1.into()),
        Parameter::Text(request.location.database.clone().unwrap_or_default()),
        Parameter::Text(request.location.schema.clone()),
        Parameter::Text(request.kind.as_str().into()),
    ];
    let sql = match &request.recorded {
        None => "DELETE FROM sqb_warehouse_scan_tokens WHERE location_id=$1 AND target=$2 \
                 AND state_database=$3 AND state_schema=$4 AND kind=$5"
            .to_owned(),
        Some(recorded) => {
            let mirrored: Option<i64> = recorded
                .mirrored
                .map(i64::try_from)
                .transpose()
                .map_err(|error| ControlError::Invalid(format!("mirrored count: {error}")))?;
            parameters.extend([
                Parameter::Text(recorded.token.clone()),
                Parameter::Boolean(recorded.reconciled),
                Parameter::Boolean(recorded.delivered),
                mirrored.map_or(Parameter::Null(NullKind::Integer), Parameter::Integer),
                Parameter::Time(transaction.now),
            ]);
            "INSERT INTO sqb_warehouse_scan_tokens (location_id, target, state_database, state_schema, kind, \
             token, reconciled, delivered, mirrored, recorded_at) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10) \
             ON CONFLICT (location_id, target, state_database, state_schema, kind) DO UPDATE SET \
             token=excluded.token, reconciled=excluded.reconciled, delivered=excluded.delivered, \
             mirrored=excluded.mirrored, recorded_at=excluded.recorded_at"
                .to_owned()
        }
    };
    let (transaction, _) = query(transaction, &sql, parameters).await?;
    commit(transaction).await?;
    Ok(WarehouseSyncResponse {
        applied: false,
        mirrored_records: None,
    })
}
