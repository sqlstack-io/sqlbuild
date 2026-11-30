//! Embedded and standalone roles share the same interruptible, durable scheduling loop.

use std::time::Duration;

use tokio::sync::watch;
use tokio::time::Instant;

use crate::health::constants::WAITING_FOR_DATABASE;
use crate::health::main::control_cause::control_cause;
use crate::health::models::{ControlTarget, ServerHealth};
use crate::scheduler::constants::{LAUNCHER_BACKOFF_DOUBLINGS, LAUNCHER_RETRY_CEILING};
use crate::scheduler::main::_scheduler_cycle::scheduler_cycle;
use crate::scheduler::models::SchedulerState;
use crate::scheduler::types::RunLauncher;
use crate::store::errors::ControlError;
use crate::store::models::ControlStore;

/// Durable database state drives work; a transient failure or a lost lease retries the next cycle, and a failing worker launcher retries with back-off while the scheduler keeps running.
pub async fn run_scheduler(
    store: &ControlStore,
    mut state: SchedulerState,
    mut shutdown: watch::Receiver<bool>,
    mut launcher: impl RunLauncher,
) -> Result<(), ControlError> {
    let mut last_lease = None;
    let mut launcher_failures: u32 = 0;
    let result = async {
        while !*shutdown.borrow() {
            let polled = match scheduler_cycle(store, state.clone()).await {
                Ok((next_state, cycle)) => {
                    state = next_state;
                    last_lease = state.lease.clone();
                    launcher.cycled(&cycle);
                    let polled = launcher.poll(store, state.lease.as_ref()).await;
                    report_launcher(state.health.as_ref(), polled.as_ref().err());
                    polled.map(|()| Instant::from_std(cycle.wait_from + cycle.wait_for))
                }
                Err(error) => Err(error),
            };
            report_cycle(state.health.as_ref(), polled.as_ref().map(|_| ()));
            let retry = Instant::now() + Duration::from_secs(1);
            let due = match polled {
                Ok(due) => {
                    launcher_failures = 0;
                    due.min(retry)
                }
                Err(error @ ControlError::Launcher(_)) => {
                    launcher_failures = launcher_failures.saturating_add(1);
                    launcher.retrying(&error);
                    Instant::now() + launcher_backoff(launcher_failures)
                }
                Err(error) if error.transient() || matches!(error, ControlError::Fenced) => {
                    launcher.retrying(&error);
                    retry
                }
                Err(error) => return Err(error),
            };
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

/// A cycle's result in the server's health: the lease moving to another server, or a launcher request failing, is no scheduler failure.
fn report_cycle(health: Option<&ServerHealth>, result: Result<(), &ControlError>) {
    let Some(health) = health else {
        return;
    };
    let now = chrono::Utc::now();
    match result {
        Ok(()) | Err(ControlError::Fenced | ControlError::Launcher(_)) => {
            health.scheduler_succeeded(now);
        }
        Err(error) => {
            let cause = control_cause(error, (&ControlTarget::default(), false))
                .map(|cause| health.locate(cause));
            let reason = match &cause {
                Some(cause) if cause.unavailable() => WAITING_FOR_DATABASE.to_owned(),
                Some(cause) => cause.message.clone(),
                None => error.to_string(),
            };
            health.scheduler_failed(&reason, (now, cause.as_ref()));
        }
    }
}

/// A launcher poll in the server's health: degraded on a launcher failure, healthy once a poll needs no retry; other failures say nothing about the launcher.
fn report_launcher(health: Option<&ServerHealth>, error: Option<&ControlError>) {
    let Some(health) = health else {
        return;
    };
    match error {
        None => health.launcher_succeeded(chrono::Utc::now()),
        Some(error @ ControlError::Launcher(_)) => {
            health.launcher_failed(&error.to_string(), chrono::Utc::now());
        }
        Some(_) => {}
    }
}

/// The wait before retrying the `failures`th launcher failure in a row: doubling from one second, at most `LAUNCHER_RETRY_CEILING`.
fn launcher_backoff(failures: u32) -> Duration {
    Duration::from_secs(1u64 << failures.saturating_sub(1).min(LAUNCHER_BACKOFF_DOUBLINGS))
        .min(LAUNCHER_RETRY_CEILING)
}
