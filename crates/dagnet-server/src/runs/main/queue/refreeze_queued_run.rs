use crate::runs::_helpers::queued::write_set_digest;
use crate::runs::models::QueuedRun;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use serde_json::json;
/// A queued member no worker has claimed now runs `request`, on another snapshot: its row takes the request, snapshot and image, and its pending nodes are projected again from that snapshot. Whether it was still unclaimed.
pub async fn refreeze_queued_run(
    transaction: ControlTransaction,
    request: QueuedRun<'_>,
) -> Result<(ControlTransaction, bool), ControlError> {
    let digest = write_set_digest(&request)?;
    let selection = serde_json::to_value(request.selection)
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    let (transaction, rows) = query(transaction,
        "UPDATE {prefix}runs SET snapshot_id=$2, image_id=$3, request_json=$4, selection_json=$5, write_set_digest=$6, node_counts_json=$7 \
         WHERE run_id=$1 AND status='queued' AND worker_instance IS NULL RETURNING run_id",
        vec![Parameter::Id(request.admission.run_id), Parameter::Id(request.admission.snapshot_id), Parameter::OptionalText(request.image_id.map(str::to_owned)),
            Parameter::Json(request.stored), Parameter::Json(selection), Parameter::Text(digest),
            Parameter::Json(json!({"pending":request.pending}))]).await?;
    if rows.is_empty() {
        return Ok((transaction, false));
    }
    let (transaction, _) = query(
        transaction,
        "DELETE FROM {prefix}run_nodes WHERE run_id=$1",
        vec![Parameter::Id(request.admission.run_id)],
    )
    .await?;
    Ok((transaction, true))
}
