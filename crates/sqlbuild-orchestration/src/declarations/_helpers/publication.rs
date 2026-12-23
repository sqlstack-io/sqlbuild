//! Publish definition projections inside the current-snapshot transaction.

use std::collections::BTreeMap;

use chrono::SecondsFormat;
use serde_json::json;
use uuid::Uuid;

use crate::declarations::_helpers::trigger_state::{previous_state, retain_calendar_ticks};
use crate::declarations::models::{Definitions, StoredTriggerState};
use crate::platform::main::health::record_trigger_problems::record_trigger_problems;
use crate::platform::types::PlatformEvent;
use crate::sensors::main::publish_sensors::publish_sensors;
use dagnet_server::declarations::main::trigger_timing::trigger_timing;
use dagnet_server::platform::models::SnapshotRecord;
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
    if definitions.triggers.is_empty() {
        return Ok(transaction);
    }
    let names = if transaction.is_postgres() {
        "SELECT jsonb_array_elements_text(CAST($3 AS JSONB))"
    } else {
        "SELECT value FROM json_each($3)"
    };
    let rows;
    (transaction, rows) = query(transaction,
        &format!("SELECT t.trigger_id, t.definition_json, s.started_at, s.last_tick_for, s.status_override \
                  FROM sqb_trigger_state s JOIN sqb_triggers t ON t.trigger_id=s.trigger_id \
                  WHERE t.location_id=$1 AND t.target=$2 AND t.kind='schedule' AND t.name IN ({names})"),
        vec![Parameter::Id(snapshot.location_id), Parameter::Text(snapshot.target.clone()),
            Parameter::Json(json!(definitions.triggers.keys().collect::<Vec<_>>()))]).await?;
    let mut previous: BTreeMap<Uuid, StoredTriggerState> = BTreeMap::new();
    for row in rows {
        let stored = decode_row::<StoredTriggerState>(row)?;
        previous.insert(stored.trigger_id, stored);
    }
    let mut schedules: Vec<_> = Vec::new();
    let mut timings: Vec<_> = Vec::new();
    let mut problems: Vec<_> = Vec::new();
    for (name, mut trigger) in definitions.triggers {
        let id = Uuid::new_v5(
            &snapshot.location_id,
            &serde_json::to_vec(&(&snapshot.target, "schedule", &name))
                .map_err(|error| ControlError::Invalid(error.to_string()))?,
        );
        let (state, dropped) = match previous.remove(&id) {
            Some(stored) => {
                let (state, dropped) = previous_state(stored, &trigger, snapshot);
                (Some(state), dropped)
            }
            None => (None, Vec::new()),
        };
        retain_calendar_ticks(&name, &mut trigger, state.as_ref(), snapshot)?;
        let definition = serde_json::to_value(&trigger)
            .map_err(|error| ControlError::Invalid(error.to_string()))?;
        schedules.push((id, name, trigger.job_key.clone(), definition));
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
        timings.push((
            id,
            status.as_str(),
            started_at.to_rfc3339_opts(SecondsFormat::Micros, true),
            next.map(|time| time.to_rfc3339_opts(SecondsFormat::Micros, true)),
        ));
        if !dropped.is_empty() {
            problems.push((
                PlatformEvent::CalendarTimesDropped {
                    trigger_id: id,
                    snapshot_id: snapshot.snapshot_id,
                    times: dropped,
                },
                None,
                None,
            ));
        }
    }
    let (definitions, states) = if transaction.is_postgres() {
        (
            "(value->>0)::uuid, value->>1, value->>2, value->3 FROM jsonb_array_elements(CAST($4 AS JSONB)) AS j(value)",
            "(value->>0)::uuid, value->>1, (value->>2)::timestamptz, (value->>3)::timestamptz FROM jsonb_array_elements(CAST($1 AS JSONB)) AS j(value)",
        )
    } else {
        (
            "json_extract(value,'$[0]'), json_extract(value,'$[1]'), json_extract(value,'$[2]'), json_extract(value,'$[3]') FROM json_each($4) WHERE true",
            "json_extract(value,'$[0]'), json_extract(value,'$[1]'), json_extract(value,'$[2]'), json_extract(value,'$[3]') FROM json_each($1) WHERE true",
        )
    };
    (transaction, _) = query(transaction,
        &format!("INSERT INTO sqb_triggers (location_id, target, snapshot_id, kind, trigger_id, name, job_key, definition_json) \
                  SELECT $1,$2,$3,'schedule',{definitions} ON CONFLICT (trigger_id) DO UPDATE SET job_key=excluded.job_key, \
                  definition_json=excluded.definition_json, snapshot_id=excluded.snapshot_id, removed_in_snapshot_id=NULL"),
        vec![Parameter::Id(snapshot.location_id), Parameter::Text(snapshot.target.clone()),
            Parameter::Id(snapshot.snapshot_id), Parameter::Json(json!(schedules))]).await?;
    (transaction, _) = query(transaction,
        &format!("INSERT INTO sqb_trigger_state (trigger_id, status, started_at, next_due_at) SELECT {states} \
                  ON CONFLICT (trigger_id) DO UPDATE SET status=excluded.status, next_due_at=excluded.next_due_at"),
        vec![Parameter::Json(json!(timings))]).await?;
    record_trigger_problems(transaction, problems).await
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
    let jobs: Vec<_> = definitions
        .jobs
        .iter()
        .map(|(name, job)| (name, "job", job))
        .chain(
            definitions
                .groups
                .iter()
                .map(|(name, group)| (name, "group", &group.job)),
        )
        .collect();
    if jobs.is_empty() {
        return Ok(transaction);
    }
    let rows =
        serde_json::to_value(jobs).map_err(|error| ControlError::Invalid(error.to_string()))?;
    let source = if transaction.is_postgres() {
        "j.value->>0, j.value->>1, j.value->2 FROM jsonb_array_elements(CAST($4 AS JSONB)) AS j(value)"
    } else {
        "json_extract(value, '$[0]'), json_extract(value, '$[1]'), json_extract(value, '$[2]') FROM json_each($4)"
    };
    let (transaction, _) = query(
        transaction,
        &format!("INSERT INTO sqb_jobs (location_id, target, snapshot_id, job_key, kind, definition_json) SELECT $1, $2, $3, {source}"),
        vec![Parameter::Id(snapshot.location_id), Parameter::Text(snapshot.target.clone()), Parameter::Id(snapshot.snapshot_id), Parameter::Json(rows)],
    ).await?;
    Ok(transaction)
}
