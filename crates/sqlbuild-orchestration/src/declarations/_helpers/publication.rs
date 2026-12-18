//! Publish definition projections inside the current-snapshot transaction.

use uuid::Uuid;

use crate::declarations::_helpers::trigger_state::{
    previous_state, retain_calendar_ticks, trigger_timing,
};
use crate::declarations::models::{Definitions, StoredTriggerState};
use crate::platform::main::health::record_trigger_problem::record_trigger_problem;
use crate::platform::models::PlatformEvent;
use crate::sensors::main::publish_sensors::publish_sensors;
use crate::snapshots::models::SnapshotRecord;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::decode_row::decode_row;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

pub(crate) async fn publish_projections(
    mut transaction: ControlTransaction,
    snapshot: &SnapshotRecord,
    definitions: Definitions,
) -> Result<ControlTransaction, ControlError> {
    transaction = publish_jobs(transaction, snapshot, &definitions).await?;
    (transaction, _) = query(transaction,
        "UPDATE sqb_triggers SET removed_in_snapshot_id=$1 WHERE location_id=$2 AND target=$3 AND removed_in_snapshot_id IS NULL",
        vec![Parameter::Id(snapshot.snapshot_id), Parameter::Id(snapshot.location_id), Parameter::Text(snapshot.target.clone())]).await?;
    transaction = publish_sensors(transaction, snapshot, &definitions).await?;
    for (name, mut trigger) in definitions.triggers {
        let id = Uuid::new_v5(
            &snapshot.location_id,
            &serde_json::to_vec(&(&snapshot.target, "schedule", &name))
                .map_err(|error| ControlError::Invalid(error.to_string()))?,
        );
        let previous;
        (transaction, previous) = query(transaction,
            "SELECT t.definition_json, s.started_at, s.last_tick_for, s.status_override FROM sqb_trigger_state s JOIN sqb_triggers t ON t.trigger_id=s.trigger_id WHERE s.trigger_id=$1",
            vec![Parameter::Id(id)]).await?;
        let (state, dropped) = match previous
            .into_iter()
            .next()
            .map(decode_row::<StoredTriggerState>)
            .transpose()?
        {
            Some(stored) => {
                let (state, dropped) = previous_state(stored, &trigger, snapshot);
                (Some(state), dropped)
            }
            None => (None, Vec::new()),
        };
        retain_calendar_ticks(&name, &mut trigger, state.as_ref(), snapshot)?;
        let definition = serde_json::to_value(&trigger)
            .map_err(|error| ControlError::Invalid(error.to_string()))?;
        (transaction, _) = query(transaction,
            "INSERT INTO sqb_triggers (trigger_id, location_id, target, kind, name, job_key, definition_json, snapshot_id) VALUES ($1,$2,$3,'schedule',$4,$5,$6,$7) \
             ON CONFLICT (trigger_id) DO UPDATE SET job_key=excluded.job_key, definition_json=excluded.definition_json, snapshot_id=excluded.snapshot_id, removed_in_snapshot_id=NULL",
            vec![Parameter::Id(id), Parameter::Id(snapshot.location_id), Parameter::Text(snapshot.target.clone()), Parameter::Text(name),
                Parameter::Text(trigger.job_key.clone()), Parameter::Json(definition), Parameter::Id(snapshot.snapshot_id)]).await?;
        let started_at = state.as_ref().map_or(
            trigger.starts_at.unwrap_or(snapshot.published_at),
            |state| state.started_at,
        );
        let (status, next) = trigger_timing(
            &trigger,
            started_at,
            state.as_ref().and_then(|state| state.last_tick_for),
            state.as_ref().and_then(|state| state.status_override),
        )?;
        (transaction, _) = query(transaction,
            "INSERT INTO sqb_trigger_state (trigger_id, status, started_at, next_due_at) VALUES ($1,$2,$3,$4) \
             ON CONFLICT (trigger_id) DO UPDATE SET status=excluded.status, next_due_at=excluded.next_due_at",
            vec![Parameter::Id(id), Parameter::Text(status.as_str().into()), Parameter::Time(started_at), Parameter::OptionalTime(next)]).await?;
        if !dropped.is_empty() {
            transaction = record_trigger_problem(
                transaction,
                (
                    PlatformEvent::CalendarTimesDropped {
                        trigger_id: id,
                        snapshot_id: snapshot.snapshot_id,
                        times: dropped,
                    },
                    None,
                    None,
                ),
            )
            .await?;
        }
    }
    Ok(transaction)
}

pub(crate) async fn publish_jobs(
    mut transaction: ControlTransaction,
    snapshot: &SnapshotRecord,
    definitions: &Definitions,
) -> Result<ControlTransaction, ControlError> {
    (transaction, _) = query(
        transaction,
        "DELETE FROM sqb_jobs WHERE location_id=$1 AND target=$2",
        vec![
            Parameter::Id(snapshot.location_id),
            Parameter::Text(snapshot.target.clone()),
        ],
    )
    .await?;
    let jobs = definitions
        .jobs
        .iter()
        .map(|(name, job)| (name, "job", job))
        .chain(
            definitions
                .groups
                .iter()
                .map(|(name, group)| (name, "group", &group.job)),
        );
    for (name, kind, job) in jobs {
        let definition =
            serde_json::to_value(job).map_err(|error| ControlError::Invalid(error.to_string()))?;
        (transaction, _) = query(transaction,
            "INSERT INTO sqb_jobs (location_id, target, job_key, snapshot_id, kind, definition_json) VALUES ($1,$2,$3,$4,$6,$5)",
            vec![Parameter::Id(snapshot.location_id), Parameter::Text(snapshot.target.clone()), Parameter::Text(name.clone()),
                Parameter::Id(snapshot.snapshot_id), Parameter::Json(definition), Parameter::Text(kind.into())]).await?;
    }
    Ok(transaction)
}
