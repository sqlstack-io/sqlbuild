//! One scheduler owns all local and container workers through leadership changes.
use crate::declarations::models::ServerPoolCaps;
use crate::launchers::constants::SLOW_SCHEDULER_CYCLE;
use crate::launchers::models::{LaunchResult, Launcher, Launchers, Workers};
use crate::launchers::types::SupervisedWorker;
use crate::runs::types::{AdmissionRequest, WorkerClaim};
use crate::scheduler::models::SchedulerCycle;
use dagnet_control::scheduler::constants::RENEW_INTERVAL_SECONDS;
use dagnet_control::scheduler::main::renew_lease::renew_lease;
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use std::io::Write;
use std::time::{Duration, Instant};
impl<C> Workers<C> {
    pub fn new(
        configuration: Launchers,
        control_variable: String,
        (days, max_cancel_grace): (u16, Duration),
    ) -> Self {
        Self {
            configuration,
            control_variable,
            active: Vec::new(),
            recovered_epoch: None,
            snapshot_files: (days, None),
            max_cancel_grace,
        }
    }
    pub fn configuration(&self) -> &Launchers {
        &self.configuration
    }
}
impl<C> Workers<C> {
    /// Each launcher's `pool_caps`, by its resolved location and target.
    pub fn pool_caps(&self) -> ServerPoolCaps {
        ServerPoolCaps {
            launchers: self
                .configuration
                .locations()
                .map(|launcher| {
                    let scope = launcher.scope();
                    (
                        (scope.location_id, scope.target.to_owned()),
                        scope.pool_caps.clone(),
                    )
                })
                .collect(),
        }
    }
}

impl<C: SupervisedWorker> crate::scheduler::types::RunLauncher for Workers<C> {
    async fn poll(
        &mut self,
        store: &ControlStore,
        lease: Option<&SchedulerLease>,
    ) -> Result<(), ControlError> {
        if let Some(lease) = lease {
            let eligible = self.configuration.dispatch_scopes();
            for location in self.configuration.locations() {
                self.entering("advancing job groups", Some(lease));
                let scope = location.scope();
                C::advance((store, lease), scope, &eligible).await?;
            }
            self.recovered_epoch = Some(
                crate::launchers::main::_recover_workers::recover_workers(
                    (&self.configuration, C::WORKER_NAMES),
                    (&mut self.active, self.recovered_epoch),
                    (store, lease),
                )
                .await?,
            );
            self.snapshot_files.1 =
                crate::launchers::main::_prune_worker_snapshots::prune_worker_snapshots(
                    (&self.configuration, C::SNAPSHOT_FILES_DIRECTORY),
                    self.snapshot_files,
                    (store, lease),
                )
                .await?;
        }
        crate::launchers::main::_poll_workers::poll_workers(
            (&mut self.active, self.max_cancel_grace),
            (&self.configuration, &self.control_variable),
            (store, lease),
        )
        .await?;
        let Some(lease) = lease else {
            return Ok(());
        };
        self.launch_available(store, lease).await
    }

    /// Never release claims until children have physically stopped, even if shutdown loses its fence.
    async fn shutdown(
        &mut self,
        store: &ControlStore,
        lease: Option<&SchedulerLease>,
    ) -> Result<(), ControlError> {
        crate::launchers::main::_shutdown_workers::shutdown_workers(
            (&mut self.active, self.max_cancel_grace),
            store,
            lease,
        )
        .await
    }

    fn cycled(&mut self, cycle: &SchedulerCycle) {
        let timings = &cycle.timings;
        if timings.total() >= SLOW_SCHEDULER_CYCLE {
            drop(writeln!(
                std::io::stderr().lock(),
                "Slow scheduler cycle: {} ms (lease {} ms, triggers {} ms, run monitor {} ms, tick cleanup {} ms, next due {} ms)",
                timings.total().as_millis(),
                timings.lease.as_millis(),
                timings.triggers.as_millis(),
                timings.monitor.as_millis(),
                timings.prune.as_millis(),
                timings.next_due.as_millis(),
            ));
        }
    }

    /// A claim whose commit outcome is unknown is adopted by the next recovery pass.
    fn retrying(&mut self, error: &ControlError) {
        let subject = match error {
            ControlError::Launcher(_) => "Worker launcher unavailable",
            ControlError::Fenced(_) => "Scheduler fenced",
            _ => "Control store unavailable",
        };
        if !matches!(error, ControlError::Launcher(_)) {
            self.recovered_epoch = None;
        }
        drop(writeln!(
            std::io::stderr().lock(),
            "{subject}; the scheduler retries: {error}"
        ));
    }
}

impl<C: SupervisedWorker> Workers<C> {
    /// Whether workers start through the Docker or Podman API, whose health the server reports.
    pub fn uses_container_api(&self) -> bool {
        !self.configuration.docker.is_empty()
    }
}

impl<C: SupervisedWorker> Workers<C> {
    async fn launch_available(
        &mut self,
        store: &ControlStore,
        lease: &SchedulerLease,
    ) -> Result<(), ControlError> {
        let mut renewed = Instant::now();
        let eligible = self.configuration.dispatch_scopes();
        for location in self.configuration.locations() {
            let scope = location.scope();
            let running = self
                .active
                .iter()
                .filter(|worker| {
                    worker.claim().request().admission().location_id == scope.location_id
                        && worker.claim().request().admission().target == scope.target
                })
                .count();
            if running < scope.max_workers.get()
                && let Launcher::Docker(docker) = location
            {
                docker.reachable().await?;
            }
            for _ in running..scope.max_workers.get() {
                crate::scheduler::types::RunLauncher::entering(
                    self,
                    "dispatching a worker",
                    Some(lease),
                );
                if renewed.elapsed() >= Duration::from_secs(RENEW_INTERVAL_SECONDS) {
                    renew_lease(store, lease).await?;
                    renewed = Instant::now();
                }
                let Some(claim) = C::next((store, lease), scope, &eligible).await? else {
                    break;
                };
                drop(writeln!(
                    std::io::stderr().lock(),
                    "Run {} claimed",
                    claim.request().admission().run_id
                ));
                let index = self.active.len();
                self.active.push(C::pending(claim));
                match self.active[index]
                    .launch((store, lease), (location, &self.control_variable))
                    .await?
                {
                    LaunchResult::Started => {}
                    LaunchResult::Rejected => {
                        self.active.swap_remove(index);
                    }
                    LaunchResult::Unavailable { ended } => {
                        if ended {
                            self.active.swap_remove(index);
                        }
                        break;
                    }
                }
            }
        }
        Ok(())
    }
}
