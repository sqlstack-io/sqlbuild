use crate::workers::models::ClaimedWorker;
use dagnet_cli::run_processes::models::RunProcessExit;
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_server::run_process::models::RunObservation;
use dagnet_server::sandbox_workers::models::StoppingRunProcess;
use dagnet_server::sandbox_workers::types::SupervisedRunProcess;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use sqlbuild_orchestration::runs::models::SqlRunHost;

use sqlbuild_orchestration::runs::models::RunChangeRequest;

use dagnet_server::runs::main::execution::advance_groups::advance_groups;
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use dagnet_server::runs::models::RunDispatch;
use dagnet_server::sandbox_workers::models::{LaunchResult, SandboxWorker, SandboxWorkerScope};
use std::collections::BTreeSet;
use uuid::Uuid;

/// Group advancement and claims must see the same eligible location targets.
fn dispatch<'a>(
    scope: SandboxWorkerScope<'a>,
    eligible: &'a BTreeSet<(Uuid, String)>,
) -> RunDispatch<'a> {
    RunDispatch {
        scope: Some((scope.location_id, scope.target)),
        eligible: Some(eligible),
    }
}

impl SupervisedRunProcess for ClaimedWorker {
    const DOCKER_IDENTITY: Option<(&'static str, &'static str)> =
        Some(crate::workers::constants::DOCKER_IDENTITY);
    async fn container_removal(
        store: &ControlStore,
        scope: (Uuid, &str),
        identity: (Uuid, Uuid),
    ) -> Result<dagnet_server::sandbox_workers::models::Removal, ControlError> {
        sqlbuild_orchestration::runs::main::execution::container_removal::container_removal(
            store, scope, identity,
        )
        .await
    }
    const RUN_PROCESS_NAMES: dagnet_process::ownership::models::RunProcessNames =
        crate::workers::constants::WORKER_NAMES;
    const SNAPSHOT_FILES_DIRECTORY: &'static str =
        crate::snapshot_files::constants::SNAPSHOT_FILES_DIRECTORY;
    async fn advance(
        (store, lease): (&ControlStore, &SchedulerLease),
        scope: SandboxWorkerScope<'_>,
        eligible: &BTreeSet<(Uuid, String)>,
    ) -> Result<(), ControlError> {
        advance_groups::<SqlRunHost>(
            store,
            lease,
            (scope.job_concurrency_caps, dispatch(scope, eligible)),
        )
        .await?;
        Ok(())
    }
    async fn next(
        (store, lease): (&ControlStore, &SchedulerLease),
        scope: SandboxWorkerScope<'_>,
        eligible: &BTreeSet<(Uuid, String)>,
    ) -> Result<Option<Self::Claim>, ControlError> {
        claim_next_run::<SqlRunHost>(
            store,
            lease,
            scope.job_concurrency_caps,
            dispatch(scope, eligible),
        )
        .await
    }
    fn pending(claim: Self::Claim) -> Self {
        ClaimedWorker {
            claim,
            child: None,
            stopping: None,
            exit: None,
            launch_failure: None,
            launch_refusal: None,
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
        location: (SandboxWorker<'_>, &str),
    ) -> Result<LaunchResult, ControlError> {
        self.start(session, location).await
    }
    type Claim = sqlbuild_orchestration::runs::models::RunClaim;
    fn claim(&self) -> &Self::Claim {
        &self.claim
    }
    fn prepare(
        location: &dagnet_server::sandbox_workers::models::DockerSandboxWorker,
        claim: &Self::Claim,
    ) -> Result<dagnet_server::sandbox_workers::models::DockerRunProcess, ControlError> {
        crate::workers::_helpers::docker::prepare(location, claim)
    }
    fn recovered(
        claim: Self::Claim,
        child: Option<dagnet_server::sandbox_workers::models::RunProcessChild>,
    ) -> Self {
        let mut worker = Self::pending(claim);
        worker.recovered = true;
        worker.launch_failure = child.is_none().then_some("docker_configuration_rejected");
        worker.child = child;
        worker
    }
    type Event = RunChangeRequest;
    fn run_process(&mut self) -> StoppingRunProcess<'_> {
        StoppingRunProcess {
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
    fn record_exit(&mut self, exit: Option<RunProcessExit>) {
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
        signal: dagnet_server::run_process::models::RunProcessSignal,
    ) {
        super::supervisor::record_signal(session, (&self.claim, state), signal).await
    }
    async fn relaunch(
        &mut self,
        session: (&ControlStore, &SchedulerLease),
        locations: (
            &dagnet_server::sandbox_workers::models::SandboxWorkers,
            &str,
        ),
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
