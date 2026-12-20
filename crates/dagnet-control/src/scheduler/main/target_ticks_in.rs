//! The newest ticks of every current trigger of one target, in a caller's transaction.

use uuid::Uuid;

use crate::scheduler::models::TickRecord;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query_records::query_records;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// Each current trigger's newest `limit` ticks (capped at 1000) scheduled at or after `since`, newest first, in one statement however many triggers the target has. It reads the host's `{prefix}triggers` table by its `trigger_id`, `location_id`, `target` and `removed_in_snapshot_id` columns.
pub async fn target_ticks_in(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
    (since, limit): (chrono::DateTime<chrono::Utc>, u32),
) -> Result<(ControlTransaction, Vec<TickRecord>), ControlError> {
    query_records(transaction,
        "SELECT tick_id, trigger_id, scheduled_for, evaluated_at, epoch, outcome, run_id, covered_by_run_id, active_run_id, \
         missed_count, first_missed_at, last_missed_at \
         FROM (SELECT k.tick_id, k.trigger_id, k.scheduled_for, k.evaluated_at, k.epoch, k.outcome, k.run_id, k.covered_by_run_id, k.active_run_id, \
               k.missed_count, k.first_missed_at, k.last_missed_at, \
               ROW_NUMBER() OVER (PARTITION BY k.trigger_id ORDER BY k.scheduled_for DESC, k.tick_id DESC) AS newest \
               FROM {prefix}ticks k JOIN {prefix}triggers t ON t.trigger_id=k.trigger_id \
               WHERE t.location_id=$1 AND t.target=$2 AND t.removed_in_snapshot_id IS NULL AND k.scheduled_for>=$3) ranked \
         WHERE newest<=$4 ORDER BY scheduled_for DESC, tick_id DESC",
        vec![Parameter::Id(location_id), Parameter::Text(target.into()), Parameter::Time(since),
            Parameter::Integer(i64::from(limit.min(1000)))]).await
}
