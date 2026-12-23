//! `lost_run_blocks`: the lost runs still blocking the nodes run `run_id` on `target`, or one of its members, failed with `R015`, and, when it is a lost run itself, the nodes it still blocks; a block whose age limit has passed is left out.

use crate::run_core::lost_runs::models::{LostRunBlock, LostRunBlocks, StaleClaimTimeout};
use crate::run_core::runs::_helpers::lifecycle::takeovers::{lost_writers, still_blocking};
use crate::run_core::runs::constants::LOST_RUN_STATEMENTS_ERROR_CODE;
use crate::run_core::runs::types::RunChangeKind;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use std::collections::BTreeSet;
use uuid::Uuid;

/// The lost runs still blocking the nodes run `run_id` on `target`, or one of its members, failed with `R015`, and, when it is a lost run itself, the nodes it still blocks; a block whose age limit has passed is left out.
pub(crate) async fn lost_run_blocks<C: RunChangeKind>(
    transaction: ControlTransaction,
    (run_id, target, limit): (Uuid, &str, StaleClaimTimeout),
) -> Result<(ControlTransaction, LostRunBlocks), ControlError> {
    let now = transaction.now;
    let (transaction, rows) = query(
        transaction,
        "SELECT node_key FROM {prefix}run_nodes WHERE kind='node' AND error_code=$2 \
         AND (run_id=$1 OR run_id IN (SELECT run_id FROM {prefix}runs WHERE parent_run_id=$1))",
        vec![
            Parameter::Id(run_id),
            Parameter::Text(LOST_RUN_STATEMENTS_ERROR_CODE.into()),
        ],
    )
    .await?;
    let failed: BTreeSet<String> = rows
        .iter()
        .filter_map(|row| Some(row.get("node_key")?.as_str()?.to_owned()))
        .collect();
    let (transaction, writers) =
        lost_writers::<C>(transaction, (run_id, target, limit), &failed).await?;
    let blocked_by: Vec<LostRunBlock> = writers
        .into_iter()
        .filter(|(writer, _)| writer.clears_at > now)
        .map(|(writer, lost_at)| LostRunBlock {
            run_id: writer.run_id,
            node_keys: writer.node_keys,
            lost_at,
            clears_at: writer.clears_at,
            warehouse_user: writer.warehouse_user,
        })
        .collect();
    let (transaction, mut blocking) =
        still_blocking::<C>(transaction, (std::iter::once(run_id), target, limit)).await?;
    Ok((
        transaction,
        LostRunBlocks {
            blocked_by,
            blocking: blocking.pop(),
        },
    ))
}
