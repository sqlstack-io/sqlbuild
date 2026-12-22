use crate::workers::models::ClaimedWorker;
use dagnet_cli::workers::models::WorkerExit;
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_server::launchers::models::StoppingWorker;
use dagnet_server::launchers::types::SupervisedWorker;
use dagnet_server::worker::models::RunObservation;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use sqlbuild_orchestration::runs::constants::UNREPORTED_END_KEYS;
use sqlbuild_orchestration::runs::models::RunChangeRequest;

impl SupervisedWorker for ClaimedWorker {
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
        let rejected = child.is_none();
        ClaimedWorker {
            claim,
            child,
            stopping: None,
            exit: None,
            launch_failure: rejected.then_some("docker_configuration_rejected"),
            recovered: true,
            forced: false,
            killed: false,
            group: None,
            relaunch: None,
            relaunched_at: None,
        }
    }
    type Event = RunChangeRequest;
    fn worker(&mut self) -> StoppingWorker<'_> {
        StoppingWorker {
            run_id: self.claim.request.run_id,
            child: &mut self.child,
            stopping: &mut self.stopping,
            exited: self.exit.is_some(),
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
    ) -> Result<(), ControlError> {
        self.finish_unreported(session, state, UNREPORTED_END_KEYS[1])
            .await
    }
}
