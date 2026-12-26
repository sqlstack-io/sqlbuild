//! Publish definition projections inside the current-snapshot transaction.

use chrono::{DateTime, Utc};

use crate::declarations::models::Definitions;
use crate::platform::main::health::record_trigger_problems::record_trigger_problems;
use crate::platform::types::PlatformEvent;
use crate::sensors::main::publish_sensors::publish_sensors;
use dagnet_server::declarations::main::publish_jobs::publish_jobs;
use dagnet_server::declarations::main::publish_schedules::publish_schedules;
use dagnet_server::platform::models::SnapshotRecord;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// Publishes jobs, then schedules, whose publish retires the target's triggers, sensors included,
/// before sensors publish again.
pub(crate) async fn publish_projections(
    transaction: ControlTransaction,
    snapshot: &SnapshotRecord,
    mut definitions: Definitions,
) -> Result<ControlTransaction, ControlError> {
    let transaction = publish_jobs(
        transaction,
        snapshot,
        &definitions.jobs,
        &definitions.groups,
    )
    .await?;
    let (transaction, dropped) = publish_schedules(
        transaction,
        snapshot,
        std::mem::take(&mut definitions.triggers),
    )
    .await?;
    let transaction = publish_sensors(transaction, snapshot, &definitions).await?;
    let problems: Vec<(PlatformEvent, Option<PlatformEvent>, Option<DateTime<Utc>>)> = dropped
        .into_iter()
        .map(|(trigger_id, times)| {
            (
                PlatformEvent::CalendarTimesDropped {
                    trigger_id,
                    snapshot_id: snapshot.snapshot_id,
                    times,
                },
                None,
                None,
            )
        })
        .collect();
    record_trigger_problems(transaction, problems).await
}
