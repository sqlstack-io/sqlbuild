//! Sensor publication keeps operator overrides and immutable cursor history across deployments; a sensor starts no one job. A new sensor, or a polling sensor that now waits for events, starts from now, and a deployment that turns a paused sensor on applies its `on_resume`, else starts it from now.

use serde_json::json;

use crate::declarations::models::{Definitions, TriggerStatus};
use crate::sensors::_helpers::events::trial::sensor_trigger_id;
use crate::sensors::_helpers::ticks::resume::{abandon_in_flight, skip_to_now};
use crate::sensors::main::read_sensor_cursor::read_sensor_cursor;
use crate::sensors::models::{EventScope, SensorResume};
use crate::snapshots::models::SnapshotRecord;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

pub(crate) async fn publish_sensors(
    mut transaction: ControlTransaction,
    snapshot: &SnapshotRecord,
    definitions: &Definitions,
) -> Result<ControlTransaction, ControlError> {
    for (name, sensor) in &definitions.sensors {
        let trigger_id = sensor_trigger_id(snapshot.location_id, &snapshot.target, name);
        let previous;
        (transaction, previous) = query(
            transaction,
            "SELECT s.status, s.status_override, t.definition_json FROM sqb_trigger_state s \
             JOIN sqb_triggers t ON t.trigger_id=s.trigger_id WHERE s.trigger_id=$1",
            vec![Parameter::Id(trigger_id)],
        )
        .await?;
        (transaction, _) = query(transaction,
            "INSERT INTO sqb_triggers (trigger_id,location_id,target,kind,name,job_key,definition_json,snapshot_id) \
             VALUES ($1,$2,$3,'sensor',$4,NULL,$5,$6) ON CONFLICT (trigger_id) DO UPDATE \
             SET job_key=NULL,definition_json=excluded.definition_json,snapshot_id=excluded.snapshot_id,removed_in_snapshot_id=NULL",
            vec![Parameter::Id(trigger_id), Parameter::Id(snapshot.location_id), Parameter::Text(snapshot.target.clone()),
                Parameter::Text(name.clone()), Parameter::Json(json!(sensor)), Parameter::Id(snapshot.snapshot_id)]).await?;
        let status = sensor.default_status;
        (transaction, _) = query(transaction,
            "INSERT INTO sqb_trigger_state (trigger_id,status,started_at,next_due_at) VALUES ($1,$2,$3,$3) \
             ON CONFLICT (trigger_id) DO UPDATE SET status=COALESCE(sqb_trigger_state.status_override,excluded.status), \
             next_due_at=excluded.next_due_at",
            vec![Parameter::Id(trigger_id), Parameter::Text(status.as_str().into()), Parameter::Time(snapshot.published_at)]).await?;
        let resume = match previous.first() {
            None => Some(SensorResume::Skip),
            Some(row)
                if sensor.when.is_some()
                    && row["definition_json"]
                        .get("when")
                        .is_none_or(serde_json::Value::is_null) =>
            {
                Some(SensorResume::Skip)
            }
            Some(row) => {
                let turned_on = row["status_override"].is_null()
                    && row["status"].as_str() == Some(TriggerStatus::Paused.as_str())
                    && status == TriggerStatus::Running;
                turned_on.then(|| sensor.on_resume.unwrap_or(SensorResume::Skip))
            }
        };
        if resume == Some(SensorResume::Skip) {
            let scope = EventScope {
                trigger_id,
                location_id: snapshot.location_id,
                target: &snapshot.target,
                snapshot_id: snapshot.snapshot_id,
                origin: None,
            };
            let cursor;
            (transaction, cursor) = read_sensor_cursor(transaction, trigger_id).await?;
            transaction = abandon_in_flight(transaction, trigger_id).await?;
            (transaction, _) = skip_to_now(transaction, scope, (sensor, &cursor)).await?;
        }
    }
    Ok(transaction)
}
