//! Embedded and standalone roles share the same interruptible, durable scheduling loop.

use tokio::sync::watch;
use tokio::time::Instant;

use crate::scheduler::_helpers::cycle_outcome::{next_cycle, report_launcher};
use crate::scheduler::main::_scheduler_cycle::scheduler_cycle;
use crate::scheduler::models::{SchedulerRetries, SchedulerState};
use crate::scheduler::types::RunLauncher;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// Durable database state drives work; a transient failure or a lost lease retries the next cycle, and a failing worker launcher, or a step fenced again and again, retries with back-off while the scheduler keeps running.
pub async fn run_scheduler(
    store: &ControlStore,
    mut state: SchedulerState,
    mut shutdown: watch::Receiver<bool>,
    mut launcher: impl RunLauncher,
) -> Result<(), ControlError> {
    let mut last_lease = None;
    let mut retries = SchedulerRetries::default();
    let result = async {
        while !*shutdown.borrow() {
            let polled = match scheduler_cycle(store, state.clone()).await {
                Ok((next_state, cycle)) => {
                    state = next_state;
                    last_lease = state.lease.clone();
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
                Err(error) => Err(error),
            };
            let due = next_cycle(state.health.as_ref(), polled, (&mut launcher, &mut retries))?;
            tokio::select! {
                _ = tokio::time::sleep_until(due) => {},
                result = shutdown.changed() => { if result.is_err() { break; } },
            }
        }
        Ok(())
    }
    .await;
    let stopped = launcher.shutdown(store, last_lease.as_ref()).await;
    result.and(stopped)
}
