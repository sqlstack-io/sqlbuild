//! A new leader resumes supervising pinned containers without relaunching their execution.

use std::collections::BTreeSet;
use std::io::Write;

use crate::runs::main::claims::list_run_claims::list_run_claims;
use dagnet_control::scheduler::main::renew_lease::renew_lease;
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

use dagnet_process::ownership::main::recover_worker::recover_worker;

use crate::launchers::models::{Launcher, Launchers, WorkerChild};
use crate::launchers::types::SupervisedWorker;
use crate::runs::types::{AdmissionRequest, WorkerClaim};
use dagnet_process::ownership::models::WorkerNames;
pub(in crate::launchers) async fn recover_workers<C: SupervisedWorker>(
    (configuration, names): (&Launchers, WorkerNames),
    (active, recovered_epoch): (&mut Vec<C>, Option<i64>),
    (store, lease): (&ControlStore, &SchedulerLease),
) -> Result<i64, ControlError> {
    if recovered_epoch == Some(lease.epoch) {
        return Ok(lease.epoch);
    }
    let mut known: BTreeSet<_> = active
        .iter()
        .map(|worker| worker.claim().claim_id())
        .collect();
    for location in configuration.locations() {
        let scope = location.scope();
        let mut after = None;
        loop {
            dagnet_control::scheduler::main::entering::entering(
                "recovering a page of workers",
                Some(lease),
            );
            renew_lease(store, lease).await?;
            let claims =
                list_run_claims::<C::Claim>(store, (scope.location_id, scope.target), after)
                    .await?;
            let Some(last) = claims.last() else {
                break;
            };
            after = Some(last.request().admission().run_id);
            for claim in claims {
                if !known.insert(claim.claim_id()) {
                    continue;
                }
                adopt_worker((active, claim), (location, names), (store, lease)).await?;
            }
        }
    }
    Ok(lease.epoch)
}

fn recover_child<C: SupervisedWorker>(
    location: Launcher<'_>,
    claim: &C::Claim,
    names: WorkerNames,
) -> Result<Option<WorkerChild>, ControlError> {
    Ok(match location {
        Launcher::Local(location) => Some(WorkerChild::RecoveredLocal(recover_worker(
            &location.claim(claim.claim_id(), names),
        )?)),
        Launcher::Docker(location) => match C::prepare(location, claim) {
            Ok(child) => Some(WorkerChild::Docker(child)),
            Err(ControlError::Invalid(_)) => None,
            Err(error) => return Err(error),
        },
    })
}

/// Retain the claim before publication so a failed write can be retried during shutdown.
async fn adopt_worker<C: SupervisedWorker>(
    (active, claim): (&mut Vec<C>, C::Claim),
    (location, names): (Launcher<'_>, WorkerNames),
    (store, lease): (&ControlStore, &SchedulerLease),
) -> Result<(), ControlError> {
    let child = recover_child::<C>(location, &claim, names)?;
    drop(writeln!(
        std::io::stderr().lock(),
        "Worker supervision recovered for run {}",
        claim.request().admission().run_id
    ));
    let rejected = child.is_none();
    let index = active.len();
    active.push(C::recovered(claim, child));
    if rejected {
        active[index].report_launch(store, Some(lease)).await?;
    }
    Ok(())
}
