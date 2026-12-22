use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

use crate::runs::main::queue::rewrite_queued_request::rewrite_queued_request;
use crate::runs::models::QueuedRun;
use std::collections::BTreeSet;
/// A queued run no worker has claimed no longer selects `removed`: its row takes the new request and their pending nodes go. Whether it was still unclaimed.
pub async fn narrow_queued_run(
    transaction: ControlTransaction,
    request: QueuedRun<'_>,
    removed: &BTreeSet<String>,
) -> Result<(ControlTransaction, bool), ControlError> {
    let id = request.admission.run_id;
    let (mut transaction, unclaimed) = rewrite_queued_request(transaction, request).await?;
    if !unclaimed {
        return Ok((transaction, false));
    }
    for node in removed {
        (transaction, _) = query(
            transaction,
            "DELETE FROM {prefix}run_nodes WHERE run_id=$1 AND node_key=$2 AND status='pending'",
            vec![Parameter::Id(id), Parameter::Text(node.clone())],
        )
        .await?;
    }
    Ok((transaction, true))
}
