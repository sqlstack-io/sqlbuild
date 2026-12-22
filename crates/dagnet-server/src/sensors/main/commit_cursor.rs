use crate::sensors::models::SensorCursor;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use serde_json::json;
use uuid::Uuid;
pub async fn commit_cursor(
    transaction: ControlTransaction,
    trigger_id: Uuid,
    cursor: &SensorCursor,
) -> Result<ControlTransaction, ControlError> {
    let (transaction, _) = query(
        transaction,
        "UPDATE {prefix}trigger_state SET cursor_json=$1 WHERE trigger_id=$2",
        vec![Parameter::Json(json!(cursor)), Parameter::Id(trigger_id)],
    )
    .await?;
    Ok(transaction)
}
