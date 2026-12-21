//! A new leader resumes supervising pinned containers without relaunching their execution.

use std::collections::BTreeSet;
use std::io::Write;

use dagnet_control::scheduler::main::renew_lease::renew_lease;
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use sqlbuild_orchestration::runs::main::listings::list_run_claims::list_run_claims;

use dagnet_process::ownership::main::recover_worker::recover_worker;

use crate::workers::models::{ClaimedWorker, Workers};
use dagnet_server::launchers::models::{Launcher, WorkerChild};

impl Workers {
    pub(in crate::workers) async fn recover(
        &mut self,
        store: &ControlStore,
        lease: &SchedulerLease,
    ) -> Result<(), ControlError> {
        if self.recovered_epoch == Some(lease.epoch) {
            return Ok(());
        }
        let mut known: BTreeSet<_> = self
            .active
            .iter()
            .map(|worker| worker.claim.claim_id)
            .collect();
        for location in self.configuration.locations() {
            let scope = location.scope();
            let mut after = None;
            loop {
                dagnet_server::scheduler::types::RunLauncher::entering(
                    self,
                    "recovering a page of workers",
                    Some(lease),
                );
                renew_lease(store, lease).await?;
                let claims =
                    list_run_claims(store, (scope.location_id, scope.target), after).await?;
                let Some(last) = claims.last() else {
                    break;
                };
                after = Some(last.request.run_id);
                for claim in claims {
                    if !known.insert(claim.claim_id) {
                        continue;
                    }
                    let child = match location {
                        Launcher::Local(location) => {
                            Some(WorkerChild::RecoveredLocal(recover_worker(
                                &location
                                    .claim(claim.claim_id, crate::workers::constants::WORKER_NAMES),
                            )?))
                        }
                        Launcher::Docker(location) => {
                            match crate::workers::_helpers::docker::prepare(location, &claim) {
                                Ok(child) => Some(WorkerChild::Docker(child)),
                                Err(ControlError::Invalid(_)) => None,
                                Err(error) => return Err(error),
                            }
                        }
                    };
                    drop(writeln!(
                        std::io::stderr().lock(),
                        "Worker supervision recovered for run {}",
                        claim.request.run_id
                    ));
                    let rejected = child.is_none();
                    let index = self.active.len();
                    self.active.push(ClaimedWorker {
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
                    });
                    if rejected {
                        self.active[index]
                            .publish_launch_failure(store, lease)
                            .await?;
                    }
                }
            }
        }
        self.recovered_epoch = Some(lease.epoch);
        Ok(())
    }
}
