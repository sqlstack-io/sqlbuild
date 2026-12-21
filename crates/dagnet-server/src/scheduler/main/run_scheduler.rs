//! Embedded and standalone roles share the same interruptible, durable scheduling loop.
use crate::scheduler::types::SchedulerHost;

use tokio::sync::watch;
use tokio::time::Instant;

use crate::scheduler::_helpers::leadership::supervise;
use crate::scheduler::_helpers::next_cycle::report_launcher;
use crate::scheduler::constants::{MAX_RESTARTS, RESTART_WINDOW};

use crate::scheduler::models::{SchedulerCycle, SchedulerRetries, SchedulerState};
use crate::scheduler::types::RunLauncher;
use dagnet_control::scheduler::constants::LEASE_TTL_SECONDS;
use dagnet_control::scheduler::main::entering::entering;
use dagnet_control::scheduler::models::SchedulerProgress as Progress;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// Durable database state drives work; a transient failure or a lost lease retries the next cycle, and a failing worker launcher, or a step fenced again and again, retries with back-off while the scheduler keeps running.
pub async fn run_scheduler<H: SchedulerHost>(
    store: &ControlStore,
    mut state: SchedulerState,
    mut shutdown: watch::Receiver<bool>,
    mut launcher: impl RunLauncher,
) -> Result<(), ControlError> {
    let mut restarts: Vec<Instant> = Vec::new();
    let result = loop {
        let initial = (
            Progress::new("starting", state.lease.as_ref()),
            state.health.clone(),
        );
        let cycles = async {
            let mut retries = SchedulerRetries::default();
            while !*shutdown.borrow() {
                let polled = match SchedulerState::scheduler_cycle::<H>(store, state.clone()).await
                {
                    Ok((next_state, cycle)) => {
                        state = next_state;
                        poll_launcher(store, (&state, cycle), &mut launcher).await
                    }
                    Err(error) => Err(error),
                };
                let due = SchedulerRetries::next_cycle::<H>(
                    state.health.as_ref(),
                    polled,
                    (&mut launcher, &mut retries),
                )?;
                entering("waiting for the next cycle", state.lease.as_ref());
                tokio::select! {
                    _ = tokio::time::sleep_until(due) => {},
                    result = shutdown.changed() => { if result.is_err() { break; } },
                }
            }
            Ok(())
        };
        let stalled = match supervise::<H>(store.into(), initial, cycles).await {
            Ok(Some(step)) => step,
            Ok(None) => break Ok(()),
            Err(error) => break Err(error),
        };
        state.lease = None;
        let Some(next) = restart_after_stall::<H>(&state, stalled, restarts) else {
            let _ = shutdown.wait_for(|stop| *stop).await;
            break Ok(());
        };
        restarts = next;
        tokio::select! {
            () = tokio::time::sleep(std::time::Duration::from_secs(LEASE_TTL_SECONDS.unsigned_abs())) => {},
            _ = shutdown.wait_for(|stop| *stop) => break Ok(()),
        }
    };
    let stopped = launcher.shutdown(store, state.lease.as_ref()).await;
    result.and(stopped)
}

async fn poll_launcher(
    store: &ControlStore,
    (state, cycle): (&SchedulerState, SchedulerCycle),
    launcher: &mut impl RunLauncher,
) -> Result<(Instant, bool), ControlError> {
    entering("polling the worker launcher", state.lease.as_ref());
    launcher.cycled(&cycle);
    let polled = launcher.poll(store, state.lease.as_ref()).await;
    report_launcher(state.health.as_ref(), polled.as_ref().err());
    polled.map(|()| {
        (
            Instant::from_std(cycle.wait_from + cycle.wait_for),
            cycle.leader,
        )
    })
}

/// Keep the physical workers across elections, but stop re-electing a repeatedly stuck scheduler.
fn restart_after_stall<H: SchedulerHost>(
    state: &SchedulerState,
    stalled: Progress,
    mut restarts: Vec<Instant>,
) -> Option<Vec<Instant>> {
    restarts.retain(|at| at.elapsed() < RESTART_WINDOW);
    H::log(&format!(
        "scheduler_stalled step=\"{}\" elapsed_ms={} restarts={}",
        stalled.step,
        stalled.since.elapsed().as_millis(),
        restarts.len()
    ));
    if restarts.len() >= MAX_RESTARTS {
        if let Some(health) = &state.health {
            health.scheduler_failed(
                &format!(
                    "stalled while {} after {MAX_RESTARTS} restarts",
                    stalled.step
                ),
                (chrono::Utc::now(), None),
            );
        }
        return None;
    }
    restarts.push(Instant::now());
    Some(restarts)
}
