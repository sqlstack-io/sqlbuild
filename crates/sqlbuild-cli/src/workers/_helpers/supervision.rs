use crate::workers::models::ClaimedWorker;
use dagnet_cli::workers::models::WorkerExit;
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_server::launchers::models::StoppingWorker;
use dagnet_server::launchers::types::SupervisedWorker;
use dagnet_server::worker::models::RunObservation;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use sqlbuild_orchestration::runs::models::SqlRunHost;

use sqlbuild_orchestration::runs::models::RunChangeRequest;

use dagnet_server::launchers::models::{LaunchResult, Launcher, LauncherScope};
use dagnet_server::runs::main::execution::advance_groups::advance_groups;
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use dagnet_server::runs::models::RunDispatch;
use std::collections::BTreeSet;
use uuid::Uuid;

/// Group advancement and claims must see the same eligible location targets.
fn dispatch<'a>(
    scope: LauncherScope<'a>,
    eligible: &'a BTreeSet<(Uuid, String)>,
) -> RunDispatch<'a> {
    RunDispatch {
        scope: Some((scope.location_id, scope.target)),
        eligible: Some(eligible),
    }
}

impl SupervisedWorker for ClaimedWorker {
    const WORKER_NAMES: dagnet_process::ownership::models::WorkerNames =
        crate::workers::constants::WORKER_NAMES;
    const SNAPSHOT_FILES_DIRECTORY: &'static str =
        crate::snapshot_files::constants::SNAPSHOT_FILES_DIRECTORY;
    async fn advance(
        (store, lease): (&ControlStore, &SchedulerLease),
        scope: LauncherScope<'_>,
        eligible: &BTreeSet<(Uuid, String)>,
    ) -> Result<(), ControlError> {
        advance_groups::<SqlRunHost>(store, lease, (scope.pool_caps, dispatch(scope, eligible)))
            .await?;
        Ok(())
    }
    async fn next(
        (store, lease): (&ControlStore, &SchedulerLease),
        scope: LauncherScope<'_>,
        eligible: &BTreeSet<(Uuid, String)>,
    ) -> Result<Option<Self::Claim>, ControlError> {
        claim_next_run::<SqlRunHost>(store, lease, scope.pool_caps, dispatch(scope, eligible)).await
    }
    fn pending(claim: Self::Claim) -> Self {
        ClaimedWorker {
            claim,
            child: None,
            stopping: None,
            exit: None,
            launch_failure: None,
            recovered: false,
            forced: false,
            killed: false,
            group: None,
            relaunch: None,
            relaunched_at: None,
        }
    }
    async fn launch(
        &mut self,
        session: (&ControlStore, &SchedulerLease),
        location: (Launcher<'_>, &str),
    ) -> Result<LaunchResult, ControlError> {
        self.start(session, location).await
    }
    type Claim = sqlbuild_orchestration::runs::models::RunClaim;
    fn claim(&self) -> &Self::Claim {
        &self.claim
    }
    fn prepare(
        location: &dagnet_server::launchers::models::DockerLauncher,
        claim: &Self::Claim,
    ) -> Result<dagnet_server::launchers::models::DockerWorker, ControlError> {
        crate::workers::_helpers::docker::prepare(location, claim)
    }
    fn recovered(
        claim: Self::Claim,
        child: Option<dagnet_server::launchers::models::WorkerChild>,
    ) -> Self {
        let mut worker = Self::pending(claim);
        worker.recovered = true;
        worker.launch_failure = child.is_none().then_some("docker_configuration_rejected");
        worker.child = child;
        worker
    }
    type Event = RunChangeRequest;
    fn worker(&mut self) -> StoppingWorker<'_> {
        StoppingWorker {
            run_id: self.claim.request.run_id,
            child: &mut self.child,
            stopping: &mut self.stopping,
            exited: self.exit.is_some(),
            forced: &mut self.forced,
            killed: &mut self.killed,
            relaunched_at: self.relaunched_at,
            relaunch: self.relaunch.as_ref(),
        }
    }
    /// Record the worker's exit once it is seen; its process group may be reused from then on, so a forced stop, even one that retries shutdown while the store is away, must no longer signal it.
    fn record_exit(&mut self, exit: Option<WorkerExit>) {
        self.exit = self.exit.or(exit);
        if self.exit.is_some()
            && let Some(group) = self.group.take()
        {
            crate::dev_stop::main::stop_switch::stop_switch().forget_group(group);
        }
    }

    async fn record_signal(
        &self,
        session: (&ControlStore, Option<&SchedulerLease>),
        state: &RunObservation,
        signal: dagnet_server::worker::models::WorkerSignal,
    ) {
        super::supervisor::record_signal(session, (&self.claim, state), signal).await
    }
    async fn relaunch(
        &mut self,
        session: (&ControlStore, &SchedulerLease),
        locations: (&dagnet_server::launchers::models::Launchers, &str),
        state: &RunObservation,
    ) -> Result<bool, ControlError> {
        self.retry_container(session, locations, state).await
    }
    async fn resume_launch(
        &mut self,
        session: (&ControlStore, &SchedulerLease),
    ) -> Result<bool, ControlError> {
        self.resume_container(session).await
    }
    async fn report_launch(
        &mut self,
        store: &ControlStore,
        lease: Option<&SchedulerLease>,
    ) -> Result<(), ControlError> {
        if self.launch_failure.is_some() {
            self.publish_launch_failure(store, lease.ok_or(ControlError::Fenced(None))?)
                .await?;
        }
        Ok(())
    }
    async fn report_end(
        &mut self,
        session: (&ControlStore, &SchedulerLease),
        state: &RunObservation,
        event: &str,
    ) -> Result<(), ControlError> {
        self.finish_unreported(session, state, event).await
    }
}
