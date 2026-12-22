use crate::runs::_helpers::retries::selection_of;
use crate::runs::constants::RETRY_ACTOR;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use std::collections::BTreeSet;
use uuid::Uuid;
/// Every node the run's automatic retries select, whatever became of them.
pub async fn retried_nodes(
    transaction: ControlTransaction,
    run_id: Uuid,
) -> Result<(ControlTransaction, BTreeSet<String>), ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT selection_json FROM {prefix}runs WHERE rerun_of_run_id=$1 AND requested_by=$2 AND parent_run_id IS NULL",
        vec![Parameter::Id(run_id), Parameter::Text(RETRY_ACTOR.into())],
    )
    .await?;
    let mut nodes: BTreeSet<String> = BTreeSet::new();
    for row in &rows {
        nodes.extend(selection_of(&row["selection_json"])?);
    }
    Ok((transaction, nodes))
}
