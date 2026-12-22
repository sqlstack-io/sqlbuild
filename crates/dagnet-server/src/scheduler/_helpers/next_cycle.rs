//! What a scheduling cycle's result means for the server's health and for when the next cycle runs.
use crate::scheduler::types::SchedulerHost;

use std::time::Duration;

use tokio::time::Instant;

use crate::health::constants::WAITING_FOR_DATABASE;
use crate::health::models::ServerHealth;
use crate::scheduler::constants::{
    LAUNCHER_BACKOFF_DOUBLINGS, LAUNCHER_RETRY_CEILING, REPEATED_FENCES,
};
use crate::scheduler::models::SchedulerRetries;
use crate::scheduler::types::RunLauncher;
use dagnet_store::causes::main::control_cause::control_cause;
use dagnet_store::causes::main::control_outage::control_outage;
use dagnet_store::causes::main::log_statement_timeout::log_statement_timeout;
use dagnet_store::causes::models::ControlTarget;
use dagnet_store::store::errors::ControlError;

impl SchedulerRetries {
    /// Record `polled`, the due time and whether this server led the cycle, in the server's health and say when the next cycle runs: when it is due, at most a second away; after a failing worker launcher, or a cycle stopped at the control database's statement limit, a wait that doubles; after the control database being unavailable otherwise, which includes a refused login, a second away; after a lost lease, a second away until the same step is fenced `REPEATED_FENCES` times in a row, then a wait that doubles while the Scheduler row fails naming the step; the cycle after a fence, which finds the lease gone and leads nothing, neither ends nor reports the run of fences. Cycles stopped at the statement limit leave health as it was until they have gone on for `failing_after`; only a cycle that completes ends that streak, and a launcher failure or lost lease within it leaves the cycle's health as it was. A timed-out cycle neither ends nor joins a run of fences, and the cycle after a fence neither ends nor joins a streak of timeouts, so alternating fences and timeouts still turn the row failing. A failure retrying can't fix ends the scheduler.
    pub fn next_cycle<H: SchedulerHost>(
        health: Option<&ServerHealth>,
        polled: Result<(Instant, bool), ControlError>,
        (launcher, retries): (&mut impl RunLauncher, &mut SchedulerRetries),
    ) -> Result<Instant, ControlError> {
        let retry = Instant::now() + Duration::from_secs(1);
        let timed_out: bool = polled.as_ref().is_err_and(ControlError::timed_out);
        let rejoining = if timed_out {
            retries.rejoining
        } else {
            std::mem::take(&mut retries.rejoining)
        };
        let after_fence = rejoining && matches!(polled, Ok((_, false)));
        let fenced: bool = matches!(polled, Err(ControlError::Fenced(_)));
        let interrupted: bool = fenced || matches!(polled, Err(ControlError::Launcher(_)));
        retries.timeouts = retries.timeouts.saturating_add(u32::from(timed_out));
        retries.timed_out_since = retries
            .timed_out_since
            .or_else(|| timed_out.then(Instant::now));
        let sustained: bool = retries
            .timed_out_since
            .is_some_and(|since| since.elapsed() >= retries.failing_after);
        if !fenced && !after_fence && !timed_out {
            retries.fences = 0;
        }
        let reported: bool = if timed_out {
            sustained
        } else {
            !fenced && !after_fence && !(interrupted && retries.timed_out_since.is_some())
        };
        if reported {
            report_cycle(health, polled.as_ref().map(|_| ()));
        }
        match polled {
            Ok((due, _)) => {
                retries.launcher_failures = 0;
                if !after_fence {
                    retries.timeouts = 0;
                    retries.timed_out_since = None;
                }
                Ok(due.min(retry))
            }
            Err(error @ ControlError::Launcher(_)) => {
                retries.launcher_failures = retries.launcher_failures.saturating_add(1);
                launcher.retrying(&error);
                Ok(Instant::now() + retry_backoff(retries.launcher_failures))
            }
            Err(error) if timed_out => {
                let wait: Duration = retry_backoff(retries.timeouts);
                log_statement_timeout(
                    "scheduler_cycle",
                    wait,
                    (
                        retries
                            .timed_out_since
                            .map_or(Duration::ZERO, |since| since.elapsed()),
                        retries.timeouts,
                    ),
                );
                launcher.retrying(&error);
                Ok(Instant::now() + wait)
            }
            Err(error @ ControlError::Fenced(step)) => {
                let same_step =
                    retries.fenced_step.map(|fenced| fenced.name) == step.map(|step| step.name);
                if !same_step {
                    retries.fences = 0;
                }
                retries.fenced_step = step;
                retries.fences = retries.fences.saturating_add(1);
                retries.rejoining = true;
                let wait = retry_backoff(retries.fences.saturating_sub(1));
                if retries.fences >= REPEATED_FENCES || retries.timed_out_since.is_none() {
                    report_fences(health, retries, wait);
                }
                launcher.retrying(&error);
                Ok(Instant::now() + wait)
            }
            Err(error) if control_outage(&error) => {
                if let ControlError::WriterBudgetExceeded(step) = &error {
                    H::log(&format!(
                        "writer_budget_retry work=scheduler_cycle step=\"{step}\""
                    ));
                }
                launcher.retrying(&error);
                Ok(retry)
            }
            Err(error) => Err(error),
        }
    }
}
/// A lost lease is no scheduler failure, unless the same step keeps losing it: then the Scheduler row fails, naming the step and when the scheduler tries again.
fn report_fences(health: Option<&ServerHealth>, retries: &SchedulerRetries, wait: Duration) {
    let Some(health) = health else {
        return;
    };
    let now = chrono::Utc::now();
    if retries.fences < REPEATED_FENCES {
        health.scheduler_succeeded(now);
        return;
    }
    let step = retries
        .fenced_step
        .map_or_else(String::new, |step| format!(" while {step}"));
    health.scheduler_failed(
        &format!(
            "lost its lease {} times in a row{step}; it tries again in {} s",
            retries.fences,
            wait.as_secs()
        ),
        (now, None),
    );
}

/// A cycle's result in the server's health, other than a lost lease: a launcher request failing is no scheduler failure.
fn report_cycle(health: Option<&ServerHealth>, result: Result<(), &ControlError>) {
    let Some(health) = health else {
        return;
    };
    let now = chrono::Utc::now();
    match result {
        Ok(()) | Err(ControlError::Launcher(_)) => {
            health.scheduler_succeeded(now);
        }
        Err(error) => {
            let cause = control_cause(error, (&ControlTarget::default(), false))
                .map(|cause| health.locate(cause));
            let reason = match &cause {
                Some(cause) if cause.unavailable() || error.timed_out() => {
                    WAITING_FOR_DATABASE.to_owned()
                }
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

/// The wait before retrying the `failures`th failure in a row: doubling from one second, at most `LAUNCHER_RETRY_CEILING`.
fn retry_backoff(failures: u32) -> Duration {
    Duration::from_secs(1u64 << failures.saturating_sub(1).min(LAUNCHER_BACKOFF_DOUBLINGS))
        .min(LAUNCHER_RETRY_CEILING)
}
