//! Tick history inside a caller's transaction, so authorization and results share one view.

use uuid::Uuid;

use crate::scheduler::models::TickRecord;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query_records::query_records;
use dagnet_store::store::models::{ControlTransaction, Parameter};

pub(crate) async fn ticks_in(
    transaction: ControlTransaction,
    trigger_id: Uuid,
    limit: u32,
) -> Result<(ControlTransaction, Vec<TickRecord>), ControlError> {
    query_records(transaction,
        "SELECT tick_id, trigger_id, scheduled_for, evaluated_at, epoch, outcome, run_id, covered_by_run_id, active_run_id, \
         missed_count, first_missed_at, last_missed_at FROM sqb_ticks WHERE trigger_id=$1 ORDER BY scheduled_for DESC LIMIT $2",
        vec![Parameter::Id(trigger_id), Parameter::Integer(i64::from(limit.min(1000)))]).await
}

/// Each current trigger's newest `limit` ticks (capped at 1000) scheduled at or after `since`, newest first, in one statement however many triggers the target has.
pub(crate) async fn target_ticks_in(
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
               FROM sqb_ticks k JOIN sqb_triggers t ON t.trigger_id=k.trigger_id \
               WHERE t.location_id=$1 AND t.target=$2 AND t.removed_in_snapshot_id IS NULL AND k.scheduled_for>=$3) ranked \
         WHERE newest<=$4 ORDER BY scheduled_for DESC, tick_id DESC",
        vec![Parameter::Id(location_id), Parameter::Text(target.into()), Parameter::Time(since),
            Parameter::Integer(i64::from(limit.min(1000)))]).await
}
