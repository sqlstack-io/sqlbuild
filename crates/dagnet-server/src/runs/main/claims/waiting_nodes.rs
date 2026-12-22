use crate::runs::models::NodeWait;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query_records::query_records;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use std::collections::BTreeSet;
use uuid::Uuid;
/// The nodes the run waits for while other runs hold them.
pub async fn waiting_nodes(
    transaction: ControlTransaction,
    run_id: Uuid,
) -> Result<(ControlTransaction, BTreeSet<String>), ControlError> {
    let sql = "SELECT node_key FROM {prefix}write_claim_waits WHERE run_id=$1";
    let (transaction, waits) =
        query_records::<NodeWait>(transaction, sql, vec![Parameter::Id(run_id)]).await?;
    Ok((
        transaction,
        waits.into_iter().map(|wait| wait.node_key).collect(),
    ))
}
