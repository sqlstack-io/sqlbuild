//! Run the scheduler against the project's job and sensor definitions.
use crate::scheduler::models::ProjectScheduler;
use dagnet_server::scheduler::models::SchedulerState;
use dagnet_server::scheduler::types::RunLauncher;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use tokio::sync::watch;

pub async fn run_scheduler(
    store: &ControlStore,
    state: SchedulerState,
    shutdown: watch::Receiver<bool>,
    launcher: impl RunLauncher,
) -> Result<(), ControlError> {
    dagnet_server::scheduler::main::run_scheduler::run_scheduler::<ProjectScheduler>(
        store, state, shutdown, launcher,
    )
    .await
}
