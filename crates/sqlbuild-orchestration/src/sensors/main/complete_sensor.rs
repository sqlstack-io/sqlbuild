use crate::sensors::types::SensorEvaluationRequest;
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
/// Apply the location's answer to the tick, if it has one yet; the runs it started.
pub async fn complete_sensor(
    store: &ControlStore,
    lease: &SchedulerLease,
    evaluation: &SensorEvaluationRequest,
) -> Result<usize, ControlError> {
    dagnet_server::sensors::main::complete_sensor::complete_sensor(store, lease, evaluation).await
}
