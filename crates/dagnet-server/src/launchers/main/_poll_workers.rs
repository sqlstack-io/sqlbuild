//! Observe physical exits even without leadership. Only a fenced scheduler can resume a launch or publish its end.
use crate::launchers::constants::UNREPORTED_END_KEYS;
use crate::launchers::models::Launchers;
use crate::launchers::types::SupervisedWorker;
use crate::runs::main::liveness::observe_run::observe_run;
use crate::worker::main::kill_due::kill_due;
use crate::worker::models::{RunObservation, WorkerSignal};
use dagnet_cli::workers::main::exited::exited;
use dagnet_control::scheduler::constants::RENEW_INTERVAL_SECONDS;
use dagnet_control::scheduler::main::entering::entering;
use dagnet_control::scheduler::main::renew_lease::renew_lease;
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use std::io::Write;
use std::time::{Duration, Instant};

pub(in crate::launchers) async fn poll_workers<C: SupervisedWorker>(
    (active, max_cancel_grace): (&mut Vec<C>, Duration),
    locations: (&Launchers, &str),
    (store, lease): (&ControlStore, Option<&SchedulerLease>),
) -> Result<(), ControlError> {
    let mut renewed = Instant::now();
    for index in (0..active.len()).rev() {
        entering("inspecting a worker", lease);
        if renewed.elapsed() >= Duration::from_secs(RENEW_INTERVAL_SECONDS)
            && let Some(lease) = lease
        {
            renew_lease(store, lease).await?;
            renewed = Instant::now();
        }
        if inspect_worker(
            (&mut active[index], max_cancel_grace),
            locations,
            (store, lease),
        )
        .await?
        {
            active.swap_remove(index);
        }
    }
    Ok(())
}

/// A true result releases supervision, including a launch left for the next leader.
async fn inspect_worker<C: SupervisedWorker>(
    (claim, grace): (&mut C, Duration),
    locations: (&Launchers, &str),
    (store, lease): (&ControlStore, Option<&SchedulerLease>),
) -> Result<bool, ControlError> {
    let worker = claim.worker();
    let run_id = worker.run_id;
    let mut state = observe_run::<C::Event>(store, run_id).await?;
    if worker.relaunch.is_some() {
        let Some(lease) = lease else { return Ok(false) };
        return claim.relaunch((store, lease), locations, &state).await;
    }
    let exit = match worker.child.as_mut() {
        Some(child) => child.try_wait().await?,
        None => None,
    };
    if worker.interrupted(exit, &state) {
        let Some(lease) = lease else { return Ok(true) };
        return claim.resume_launch((store, lease)).await;
    }
    if !worker.exited
        && let Some(exit) = exit
    {
        drop(writeln!(
            std::io::stderr().lock(),
            "Worker for run {} {}",
            run_id,
            exited(exit)
        ));
    }
    claim.record_exit(exit);
    if stop_if_due((claim, grace), (store, lease), &state).await? {
        state = observe_run::<C::Event>(store, run_id).await?;
    }
    let worker = claim.worker();
    if !worker.exited && worker.child.is_some() {
        return Ok(false);
    }
    if !state.status.is_terminal() {
        let Some(lease) = lease else { return Ok(false) };
        claim.report_launch(store, Some(lease)).await?;
        claim
            .report_end((store, lease), &state, UNREPORTED_END_KEYS[0])
            .await?;
    }
    Ok(true)
}

/// Refresh the observation after a kill, since the worker may have reported its own end.
async fn stop_if_due<C: SupervisedWorker>(
    (claim, grace): (&mut C, Duration),
    session: (&ControlStore, Option<&SchedulerLease>),
    state: &RunObservation,
) -> Result<bool, ControlError> {
    let worker = claim.worker();
    if worker.exited {
        return Ok(false);
    }
    let Some(child) = worker.child.as_mut() else {
        return Ok(false);
    };
    if worker.stopping.is_none()
        && let Some(cause) = state.stop_reason(worker.relaunched_at)
    {
        drop(writeln!(
            std::io::stderr().lock(),
            "Stopping worker for run {}: {cause}",
            worker.run_id
        ));
        child.terminate().await?;
        *worker.stopping = Some((Instant::now(), cause));
        Box::pin(claim.record_signal(session, state, WorkerSignal::Terminate)).await;
    }
    let worker = claim.worker();
    let remaining = state.stopping_until.map_or(Duration::ZERO, |until| {
        (until - state.observed_at).to_std().unwrap_or_default()
    });
    if !state.force_cancel_requested
        && !worker
            .stopping
            .is_some_and(|(at, _)| kill_due(at.elapsed(), remaining, grace))
    {
        return Ok(false);
    }
    *worker.forced |= state.force_cancel_requested;
    if let Some(child) = worker.child.as_mut() {
        child.kill().await?;
    }
    if !*worker.killed {
        *worker.killed = true;
        Box::pin(claim.record_signal(session, state, WorkerSignal::Kill)).await;
    }
    if let Some(child) = claim.worker().child.as_mut() {
        let exit = child.try_wait().await?;
        claim.record_exit(exit);
    }
    Ok(true)
}
