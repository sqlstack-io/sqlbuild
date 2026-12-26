//! One check's stored results, read in the caller's transaction.

use uuid::Uuid;

use crate::warehouse_history::_helpers::checks::AuditRow;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query_records::query_records;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// One check's results, newest first.
pub(crate) async fn check_results(
    transaction: ControlTransaction,
    (location_id, target, binding_key): (Uuid, &str, &str),
    limit: u32,
) -> Result<(ControlTransaction, Vec<AuditRow>), ControlError> {
    query_records(transaction,
        "SELECT event_id,record_json AS record,ignored FROM sqb_warehouse_audit_results \
         WHERE location_id=$1 AND target=$2 AND binding_key=$3 ORDER BY observed_at DESC,event_id DESC LIMIT $4",
        vec![Parameter::Id(location_id), Parameter::Text(target.into()), Parameter::Text(binding_key.into()),
            Parameter::Integer(i64::from(limit.clamp(1, 1000)))]).await
}
