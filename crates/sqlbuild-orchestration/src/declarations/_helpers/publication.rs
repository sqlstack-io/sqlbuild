//! Publish definition projections inside the current-snapshot transaction.

use chrono::{DateTime, Utc};

use crate::declarations::models::Definitions;
use crate::platform::main::health::record_trigger_problems::record_trigger_problems;
use crate::platform::types::PlatformEvent;
use crate::sensors::main::publish_sensors::publish_sensors;
use dagnet_server::declarations::main::publish_calendars::publish_calendars;
use dagnet_server::declarations::main::publish_jobs::publish_jobs;
use dagnet_server::platform::models::SnapshotRecord;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use uuid::Uuid;

/// Publishes jobs, schedules and sensors, then appends calendar events in schedule-name order.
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
    let (transaction, dropped) = publish_calendars(
        transaction,
        snapshot,
        (
            std::mem::take(&mut definitions.triggers),
            std::mem::take(&mut definitions.calendar_renewals),
        ),
    )
    .await?;
    let mut transaction = publish_sensors(transaction, snapshot, &definitions).await?;
    let mut dropped: Vec<_> = dropped.into_iter().collect();
    if dropped.len() > 1 {
        let rows;
        (transaction, rows) = query(
            transaction,
            "SELECT trigger_id, name FROM sqb_triggers WHERE snapshot_id=$1 AND kind='schedule'",
            vec![Parameter::Id(snapshot.snapshot_id)],
        )
        .await?;
        let mut names: std::collections::BTreeMap<Uuid, String> = std::collections::BTreeMap::new();
        for row in rows {
            let id = serde_json::from_value::<Uuid>(row["trigger_id"].clone())
                .map_err(|error| ControlError::Schema(error.to_string()))?;
            names.insert(id, row["name"].as_str().unwrap_or_default().to_owned());
        }
        dropped.sort_by_key(|(id, _)| names.get(id));
    }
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
