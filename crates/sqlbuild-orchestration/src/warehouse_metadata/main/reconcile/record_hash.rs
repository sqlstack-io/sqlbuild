//! The hash a location and its server both give one warehouse history record, so a reconcile compares hashes instead of sending rows.

use crate::warehouse_metadata::_helpers::mirror_pages::record_hash;
use crate::warehouse_metadata::models::{
    WarehouseAuditRecord, WarehouseColumnMigrationRecord, WarehouseConsumptionRecord,
    WarehouseFingerprintRecord, WarehouseFreshnessRecord, WarehouseHistoryKind,
    WarehouseJanitorRecord, WarehouseMicrobatchRecord, WarehouseMigrationRecord,
    WarehouseNodeResultRecord, WarehouseObservationRecord, WarehouseOldNameRecord,
    WarehouseResourceCostRecord,
};
use dagnet_store::store::errors::ControlError;

/// The hash the server gives `record` when it arrives in a page of `kind`: the record read as that kind's struct, as ingestion reads it, so a location's hash matches whichever struct an untagged read gave it.
pub fn page_record_hash(
    kind: WarehouseHistoryKind,
    record: &serde_json::Value,
) -> Result<String, ControlError> {
    match kind {
        WarehouseHistoryKind::Fingerprints => typed::<WarehouseFingerprintRecord>(kind, record),
        WarehouseHistoryKind::SourceFreshness => typed::<WarehouseFreshnessRecord>(kind, record),
        WarehouseHistoryKind::AuditResults => typed::<WarehouseAuditRecord>(kind, record),
        WarehouseHistoryKind::JanitorEvents => typed::<WarehouseJanitorRecord>(kind, record),
        WarehouseHistoryKind::Migrations => typed::<WarehouseMigrationRecord>(kind, record),
        WarehouseHistoryKind::OldNameViews => typed::<WarehouseOldNameRecord>(kind, record),
        WarehouseHistoryKind::Microbatches => typed::<WarehouseMicrobatchRecord>(kind, record),
        WarehouseHistoryKind::ColumnMigrations => {
            typed::<WarehouseColumnMigrationRecord>(kind, record)
        }
        WarehouseHistoryKind::NodeResults => typed::<WarehouseNodeResultRecord>(kind, record),
        WarehouseHistoryKind::Consumption => typed::<WarehouseConsumptionRecord>(kind, record),
        WarehouseHistoryKind::Observations => typed::<WarehouseObservationRecord>(kind, record),
        WarehouseHistoryKind::ResourceCosts => typed::<WarehouseResourceCostRecord>(kind, record),
        WarehouseHistoryKind::Catalog | WarehouseHistoryKind::Statistics => {
            Err(ControlError::Invalid(format!(
                "{} observations have no record hashes",
                kind.as_str()
            )))
        }
    }
}

/// `record` read as `T`, the struct ingestion reads a page of `kind` into, and hashed.
fn typed<T: serde::de::DeserializeOwned + serde::Serialize>(
    kind: WarehouseHistoryKind,
    record: &serde_json::Value,
) -> Result<String, ControlError> {
    record_hash(
        &serde_json::from_value::<T>(record.clone()).map_err(|error| {
            ControlError::Invalid(format!("invalid {} record: {error}", kind.as_str()))
        })?,
    )
}
