//! What a scheduling cycle's result means for the server's health and for when the next cycle runs.

use std::time::Duration;

use tokio::time::Instant;

use crate::health::constants::WAITING_FOR_DATABASE;
use crate::health::main::control_cause::control_cause;
use crate::health::main::control_outage::control_outage;
use crate::health::models::{ControlTarget, ServerHealth};
use crate::scheduler::constants::{LAUNCHER_BACKOFF_DOUBLINGS, LAUNCHER_RETRY_CEILING};
use crate::scheduler::types::RunLauncher;
use crate::store::errors::ControlError;

/// Record `polled` in the server's health and say when the next cycle runs: when it is due, at most a second away; after a failing worker launcher, a wait that doubles; after the control database being unavailable, which includes a refused login, or a lost lease, a second away. A failure retrying can't fix ends the scheduler.
pub(crate) fn next_cycle(
    health: Option<&ServerHealth>,
    polled: Result<Instant, ControlError>,
    (launcher, launcher_failures): (&mut impl RunLauncher, &mut u32),
) -> Result<Instant, ControlError> {
    report_cycle(health, polled.as_ref().map(|_| ()));
    let retry = Instant::now() + Duration::from_secs(1);
    match polled {
        Ok(due) => {
            *launcher_failures = 0;
            Ok(due.min(retry))
        }
        Err(error @ ControlError::Launcher(_)) => {
            *launcher_failures = launcher_failures.saturating_add(1);
            launcher.retrying(&error);
            Ok(Instant::now() + launcher_backoff(*launcher_failures))
        }
        Err(error) if control_outage(&error) || matches!(error, ControlError::Fenced) => {
            launcher.retrying(&error);
            Ok(retry)
        }
        Err(error) => Err(error),
    }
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
pub(crate) fn report_launcher(health: Option<&ServerHealth>, error: Option<&ControlError>) {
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
