use crate::launchers::models::StoppingWorker;
use crate::worker::models::RunObservation;
use dagnet_cli::workers::models::WorkerExit;
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use std::future::Future;

/// A scheduler holds the claim until its worker exits or a live container passes to the next leader.
pub trait SupervisedWorker: Send + Sized {
    const WORKER_NAMES: dagnet_process::ownership::models::WorkerNames;
    const SNAPSHOT_FILES_DIRECTORY: &'static str;
    fn advance(
        session: (&ControlStore, &SchedulerLease),
        scope: crate::launchers::models::LauncherScope<'_>,
        eligible: &std::collections::BTreeSet<(uuid::Uuid, String)>,
    ) -> impl Future<Output = Result<(), ControlError>> + Send;
    fn next(
        session: (&ControlStore, &SchedulerLease),
        scope: crate::launchers::models::LauncherScope<'_>,
        eligible: &std::collections::BTreeSet<(uuid::Uuid, String)>,
    ) -> impl Future<Output = Result<Option<Self::Claim>, ControlError>> + Send;
    fn pending(claim: Self::Claim) -> Self;
    fn launch(
        &mut self,
        session: (&ControlStore, &SchedulerLease),
        location: (crate::launchers::models::Launcher<'_>, &str),
    ) -> impl Future<Output = Result<crate::launchers::models::LaunchResult, ControlError>> + Send;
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
    fn record_signal(
        &self,
        session: (&ControlStore, Option<&SchedulerLease>),
        state: &RunObservation,
        signal: crate::worker::models::WorkerSignal,
    ) -> impl Future<Output = ()> + Send;
    fn relaunch(
        &mut self,
        session: (&ControlStore, &SchedulerLease),
        locations: (&crate::launchers::models::Launchers, &str),
        state: &RunObservation,
    ) -> impl Future<Output = Result<bool, ControlError>> + Send;
    fn resume_launch(
        &mut self,
        session: (&ControlStore, &SchedulerLease),
    ) -> impl Future<Output = Result<bool, ControlError>> + Send;
    fn report_launch(
        &mut self,
        store: &ControlStore,
        lease: Option<&SchedulerLease>,
    ) -> impl Future<Output = Result<(), ControlError>> + Send;
    fn report_end(
        &mut self,
        session: (&ControlStore, &SchedulerLease),
        state: &RunObservation,
        event: &str,
    ) -> impl Future<Output = Result<(), ControlError>> + Send;
}
