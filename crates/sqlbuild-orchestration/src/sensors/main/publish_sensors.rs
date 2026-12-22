//! Sensor publication keeps operator overrides and immutable cursor history across deployments; a sensor starts no one job. A new sensor, or a polling sensor that now waits for events, starts from now, and a deployment that turns a paused sensor on applies its `on_resume`, else starts it from now.

use serde_json::{Value, json};

use crate::declarations::models::Definitions;
use crate::sensors::_helpers::events::publication::{
    abandon_skipped, previous_sensors, write_sensors,
};
use crate::sensors::_helpers::events::sources::deliver_current_source_events;
use crate::sensors::_helpers::events::trial::sensor_trigger_id;
use crate::sensors::models::SensorCondition;
use dagnet_server::platform::models::SnapshotRecord;
use dagnet_server::sensors::main::deployment_skip::deployment_skip;
use dagnet_server::sensors::models::EventScope;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::{ControlTransaction, Parameter};

pub(crate) async fn publish_sensors(
    transaction: ControlTransaction,
    snapshot: &SnapshotRecord,
    definitions: &Definitions,
) -> Result<ControlTransaction, ControlError> {
    if definitions.sensors.is_empty() {
        return Ok(transaction);
    }
    let (mut transaction, previous, newest) = previous_sensors(transaction, snapshot).await?;
    let mut sensors: Vec<Value> = Vec::new();
    let mut states: Vec<Value> = Vec::new();
    let mut sources: Vec<_> = Vec::new();
    let mut skipped: Vec<Value> = Vec::new();
    for (name, sensor) in &definitions.sensors {
        let trigger_id = sensor_trigger_id(snapshot.location_id, &snapshot.target, name);
        let old = previous.get(trigger_id.to_string().as_str());
        sensors.push(json!({"trigger_id":trigger_id,"name":name,"definition_json":transaction.json_cell(Parameter::Json(json!(sensor)))}));
        let status = sensor.default_status;
        let mut cursor = Value::Null;
        if let Some(after) = deployment_skip(
            (sensor.when.is_some(), status, sensor.on_resume),
            old,
            newest,
        )? {
            if old.is_some() {
                skipped.push(json!({"trigger_id":trigger_id}));
            }
            if let Some(condition) = &sensor.when {
                cursor = transaction.json_cell(Parameter::Json(after));
                if matches!(
                    condition,
                    SensorCondition::SourceNewData { .. } | SensorCondition::SourceStale { .. }
                ) {
                    sources.push((trigger_id, condition));
                }
            }
        }
        states.push(json!({"trigger_id":trigger_id,"status":status.as_str(),"cursor_json":cursor}));
    }
    transaction = abandon_skipped(transaction, skipped).await?;
    transaction = write_sensors(transaction, snapshot, (sensors, states)).await?;
    if let Some(&(trigger_id, _)) = sources.first() {
        let scope = EventScope {
            trigger_id,
            location_id: snapshot.location_id,
            target: &snapshot.target,
            snapshot_id: snapshot.snapshot_id,
            origin: None,
        };
        transaction = deliver_current_source_events(transaction, scope, &sources).await?;
    }
    Ok(transaction)
}
