//! `target_lost_run_blocks`: every lost run on `target` in location `location_id` whose block has not cleared, the oldest loss first.

use crate::run_core::lost_runs::models::{LostRunBlock, StaleClaimTimeout};
use crate::run_core::runs::_helpers::lifecycle::takeovers::still_blocking;
use crate::run_core::runs::types::RunChangeKind;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use uuid::Uuid;

/// Every lost run on `target` in location `location_id` whose block has not cleared, the oldest loss first.
pub(crate) async fn target_lost_run_blocks<C: RunChangeKind>(
    transaction: ControlTransaction,
    (location_id, target, limit): (Uuid, &str, StaleClaimTimeout),
) -> Result<(ControlTransaction, Vec<LostRunBlock>), ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT run_id FROM {prefix}runs WHERE location_id=$1 AND target=$2 \
         AND ended_at IS NOT NULL AND status IN ('failed', 'cancelled')",
        vec![
            Parameter::Id(location_id),
            Parameter::Text(target.to_owned()),
        ],
    )
    .await?;
    let runs: Vec<Uuid> = rows
        .iter()
        .filter_map(|row| row.get("run_id")?.as_str())
        .map(Uuid::parse_str)
        .collect::<Result<_, _>>()
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    let (transaction, mut blocks) =
        still_blocking::<C>(transaction, (runs.into_iter(), target, limit)).await?;
    blocks.sort_by_key(|block| (block.lost_at, block.run_id));
    Ok((transaction, blocks))
}
