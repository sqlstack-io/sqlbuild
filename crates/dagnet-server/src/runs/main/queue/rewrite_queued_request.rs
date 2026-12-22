use crate::runs::_helpers::queued::write_set_digest;
use crate::runs::models::QueuedRun;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use serde_json::json;
/// The queued run's row takes its changed request, selection and write set, unless a worker has claimed it and so already holds its request. Whether it did.
pub async fn rewrite_queued_request(
    transaction: ControlTransaction,
    request: QueuedRun<'_>,
) -> Result<(ControlTransaction, bool), ControlError> {
    let digest = write_set_digest(&request)?;
    let selection = serde_json::to_value(request.selection)
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    let (transaction, rows) = query(transaction,
        "UPDATE {prefix}runs SET request_json=$2, selection_json=$3, write_set_digest=$4, node_counts_json=$5 \
         WHERE run_id=$1 AND status='queued' AND worker_instance IS NULL RETURNING run_id",
        vec![Parameter::Id(request.admission.run_id), Parameter::Json(request.stored), Parameter::Json(selection),
            Parameter::Text(digest), Parameter::Json(json!({"pending":request.pending}))]).await?;
    Ok((transaction, !rows.is_empty()))
}
