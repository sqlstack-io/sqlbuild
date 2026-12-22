use crate::sensors::types::SensorEvaluationRequest;
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use uuid::Uuid;
/// The tick to run now, if the sensor is due and has an event or polls; `origin` starts the run links events carry.
pub async fn begin_sensor_evaluation(
    store: &ControlStore,
    lease: &SchedulerLease,
    (trigger_id, origin): (Uuid, Option<&str>),
) -> Result<Option<SensorEvaluationRequest>, ControlError> {
    dagnet_server::sensors::main::begin_sensor_evaluation::begin_sensor_evaluation::<
        crate::sensors::models::SensorDefinition,
    >(store, lease, (trigger_id, origin))
    .await
}
