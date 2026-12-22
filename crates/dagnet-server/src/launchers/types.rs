use crate::launchers::models::StoppingWorker;
use crate::worker::models::RunObservation;
use dagnet_cli::workers::models::WorkerExit;
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use std::future::Future;

/// A scheduler holds the claim until its worker exits or a live container passes to the next leader.
pub trait SupervisedWorker: Send {
    type Claim: crate::runs::types::WorkerClaim + serde::de::DeserializeOwned + Send;
    fn claim(&self) -> &Self::Claim;
    fn prepare(
        location: &crate::launchers::models::DockerLauncher,
        claim: &Self::Claim,
    ) -> Result<crate::launchers::models::DockerWorker, ControlError>;
    fn recovered(claim: Self::Claim, child: Option<crate::launchers::models::WorkerChild>) -> Self;
    type Event: crate::runs::types::StopEvent;
    fn worker(&mut self) -> StoppingWorker<'_>;
    fn record_exit(&mut self, exit: Option<WorkerExit>);
    fn report_launch(
        &mut self,
        store: &ControlStore,
        lease: Option<&SchedulerLease>,
    ) -> impl Future<Output = Result<(), ControlError>> + Send;
    fn report_end(
        &mut self,
        session: (&ControlStore, &SchedulerLease),
        state: &RunObservation,
    ) -> impl Future<Output = Result<(), ControlError>> + Send;
}
