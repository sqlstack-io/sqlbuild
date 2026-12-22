use crate::runs::models::RunChangeRequest;
use dagnet_server::worker::models::RunObservation;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use uuid::Uuid;
pub async fn observe_run(
    store: &ControlStore,
    run_id: Uuid,
) -> Result<RunObservation, ControlError> {
    dagnet_server::runs::main::liveness::observe_run::observe_run::<RunChangeRequest>(store, run_id)
        .await
}
