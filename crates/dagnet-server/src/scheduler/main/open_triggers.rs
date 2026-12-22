use crate::events::constants::OBSERVATION_WINDOW_SECONDS;
use crate::events::main::newest_events::newest_events;
use crate::events::models::PlatformEvent;
use crate::scheduler::models::PublishedTrigger;
use crate::scheduler::types::OpenTrigger;
use chrono::TimeDelta;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::{decode_row::decode_row, query::query};
use dagnet_store::store::models::{ControlTransaction, Parameter};
use serde::de::DeserializeOwned;
use std::collections::BTreeSet;
use uuid::Uuid;
/// Keep the latest skip, re-check and calendar gap until a newer snapshot or evaluation clears each one.
pub async fn open_triggers<State: DeserializeOwned, Failure: DeserializeOwned>(
    transaction: ControlTransaction,
) -> Result<(ControlTransaction, Vec<OpenTrigger<State, Failure>>), ControlError> {
    let (transaction, skipped) = open_problems::<State,Failure>(
        transaction,
        "platform_trigger_skipped",
        "NOT EXISTS (SELECT 1 FROM {prefix}sensor_evaluation_events e WHERE e.trigger_id=t.trigger_id \
         AND e.phase='completed' AND e.occurred_at>=$2)",
    )
    .await?;
    let (transaction, rechecked) = open_problems::<State,Failure>(
        transaction,
        "platform_sensor_rechecked",
        "NOT EXISTS (SELECT 1 FROM {prefix}sensor_evaluation_events e WHERE e.trigger_id=t.trigger_id \
         AND e.phase='completed' AND e.evaluation_id>=$2)",
    )
    .await?;
    let (transaction, dropped) = open_problems::<State, Failure>(
        transaction,
        "platform_calendar_times_dropped",
        "NOT EXISTS (SELECT 1 FROM {prefix}ticks k WHERE k.trigger_id=t.trigger_id \
         AND k.outcome IN ('requested','covered') AND k.evaluated_at>=p.published_at)",
    )
    .await?;
    Ok((
        transaction,
        skipped
            .into_iter()
            .chain(rechecked)
            .chain(dropped)
            .collect(),
    ))
}
/// Each trigger's newest `event_type` event whose trigger is still published in the event's snapshot and whose `open` condition holds, with `$2` bound to a re-check's evaluation or the end of a skip's observation window.
async fn open_problems<State: DeserializeOwned, Failure: DeserializeOwned>(
    transaction: ControlTransaction,
    event_type: &str,
    open: &str,
) -> Result<(ControlTransaction, Vec<OpenTrigger<State, Failure>>), ControlError> {
    let (mut transaction, events) =
        newest_events::<PlatformEvent<State, Failure>>(transaction, event_type).await?;
    let mut seen: BTreeSet<Uuid> = BTreeSet::new();
    let mut problems: Vec<OpenTrigger<State, Failure>> = Vec::new();
    for envelope in events {
        let (trigger_id, snapshot_id, bound) = match &envelope.payload.platform {
            PlatformEvent::TriggerSkipped {
                trigger_id,
                snapshot_id,
                ..
            } => (
                *trigger_id,
                *snapshot_id,
                Some(Parameter::Time(
                    envelope.occurred_at + TimeDelta::seconds(OBSERVATION_WINDOW_SECONDS),
                )),
            ),
            PlatformEvent::SensorRechecked {
                trigger_id,
                snapshot_id,
                evaluation_id,
            } => (
                *trigger_id,
                *snapshot_id,
                Some(Parameter::Id(*evaluation_id)),
            ),
            PlatformEvent::CalendarTimesDropped {
                trigger_id,
                snapshot_id,
                ..
            } => (*trigger_id, *snapshot_id, None),
            _ => continue,
        };
        if !seen.insert(trigger_id) {
            continue;
        }
        let trigger;
        (transaction, trigger) =
            open_trigger(transaction, (trigger_id, snapshot_id), (open, bound)).await?;
        if let Some(trigger) = trigger {
            problems.push((envelope, trigger));
        }
    }
    Ok((transaction, problems))
}

/// Trigger `trigger_id` while it is still published in `snapshot_id` (as `t`, its snapshot as `p`) and the `open` condition holds, with `$2` bound to the given value.
async fn open_trigger(
    transaction: ControlTransaction,
    (trigger_id, snapshot_id): (Uuid, Uuid),
    (open, bound): (&str, Option<Parameter>),
) -> Result<(ControlTransaction, Option<PublishedTrigger>), ControlError> {
    let (transaction, rows) = query(
        transaction,
        &format!(
            "SELECT t.trigger_id, t.name, t.location_id, l.name AS location_name, t.target, t.snapshot_id \
             FROM {{prefix}}triggers t JOIN {{prefix}}locations l ON l.location_id=t.location_id \
             JOIN {{prefix}}snapshots p ON p.snapshot_id=t.snapshot_id \
             WHERE t.trigger_id=$1 AND t.removed_in_snapshot_id IS NULL AND l.archived_at IS NULL AND {open}"
        ),
        [Parameter::Id(trigger_id)]
            .into_iter()
            .chain(bound)
            .collect(),
    )
    .await?;
    let trigger: Option<PublishedTrigger> = rows.into_iter().next().map(decode_row).transpose()?;
    Ok((
        transaction,
        trigger.filter(|trigger| trigger.snapshot_id == snapshot_id),
    ))
}
