use crate::runs::constants::{
    NODE_PENDING, NODE_RUNNING, NODES_PER_STATEMENT, UNFINISHED_NODE_STATUSES,
};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use std::collections::BTreeSet;
use uuid::Uuid;
/// Which of `nodes` the run has not built: still to run, or failed, skipped, cancelled or never reached, so what they hold is not this run's output.
pub async fn unsettled_nodes(
    mut transaction: ControlTransaction,
    run_id: Uuid,
    nodes: &BTreeSet<String>,
) -> Result<(ControlTransaction, BTreeSet<String>), ControlError> {
    let mut unsettled: BTreeSet<String> = BTreeSet::new();
    for chunk in nodes.iter().collect::<Vec<_>>().chunks(NODES_PER_STATEMENT) {
        let rows;
        (transaction, rows) = query(
            transaction,
            &format!(
                "SELECT node_key FROM {{prefix}}run_nodes WHERE run_id=$1 AND status IN ('{NODE_PENDING}','{NODE_RUNNING}',{UNFINISHED_NODE_STATUSES}) AND node_key IN ({})",
                Parameter::placeholders(2..=chunk.len() + 1)
            ),
            std::iter::once(Parameter::Id(run_id))
                .chain(chunk.iter().map(|key| Parameter::Text((*key).clone())))
                .collect(),
        )
        .await?;
        unsettled.extend(
            rows.iter()
                .filter_map(|row| row["node_key"].as_str().map(str::to_owned)),
        );
    }
    Ok((transaction, unsettled))
}
