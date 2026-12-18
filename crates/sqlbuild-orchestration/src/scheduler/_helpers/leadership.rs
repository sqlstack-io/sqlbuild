//! Renew independently of the work, but never indefinitely on behalf of a stalled step.

use crate::health::models::ServerHealth;
use crate::liveness::models::Liveness;
use crate::scheduler::constants::{RENEW_INTERVAL_SECONDS, STEP_TIMEOUT};
use crate::scheduler::main::renew_lease::renew_lease;
use crate::scheduler::models::SchedulerLease;
use crate::store::errors::ControlError;
use std::time::Duration;
use tokio::sync::watch;
use tokio::time::Instant;

#[derive(Clone, Debug)]
pub(crate) struct Progress {
    pub(crate) step: &'static str,
    pub(crate) since: Instant,
    lease: Option<SchedulerLease>,
}

tokio::task_local! {
    static PROGRESS: watch::Sender<Progress>;
}

impl Progress {
    pub(crate) fn new(step: &'static str, lease: Option<&SchedulerLease>) -> Self {
        Self {
            step,
            since: Instant::now(),
            lease: lease.cloned(),
        }
    }
}

pub(crate) fn entering(step: &'static str, lease: Option<&SchedulerLease>) {
    let _ = PROGRESS.try_with(|sender| sender.send_replace(Progress::new(step, lease)));
}

/// Dropping the loop also aborts its renewal task, including on shutdown or panic.
pub(crate) async fn supervise(
    store: Liveness,
    (initial, health): (Progress, Option<ServerHealth>),
    cycles: impl Future<Output = Result<(), ControlError>>,
) -> Result<Option<Progress>, ControlError> {
    let (progress, steps) = watch::channel(initial);
    let mut renewal = tokio::task::JoinSet::new();
    renewal.spawn(maintain(store, steps, health));
    tokio::select! {
        biased;
        result = renewal.join_next() => match result {
            Some(Ok(Some(step))) => Ok(Some(step)),
            Some(Err(error)) => Err(error.into()),
            _ => Err(ControlError::Invalid("scheduler renewal stopped".into())),
        },
        result = PROGRESS.scope(progress, cycles) => result.map(|()| None),
    }
}

async fn maintain(
    store: Liveness,
    mut steps: watch::Receiver<Progress>,
    health: Option<ServerHealth>,
) -> Option<Progress> {
    let period = Duration::from_secs(RENEW_INTERVAL_SECONDS);
    let mut tick = tokio::time::interval_at(Instant::now() + period, period);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        let current = steps.borrow_and_update().clone();
        let deadline = current.since + STEP_TIMEOUT;
        tokio::select! {
            biased;
            changed = steps.changed() => if changed.is_err() { return None; },
            () = tokio::time::sleep_until(deadline) => return Some(current),
            _ = tick.tick() => {
                let Some(lease) = current.lease.as_ref() else { continue };
                match tokio::time::timeout_at(deadline, renew_lease(store.clone(), lease)).await {
                    Ok(Ok(_)) => if let Some(health) = &health {
                        health.state().lease_renewed_at = Some(Instant::now());
                    },
                    Ok(Err(error)) => SchedulerLease::log(&format!("scheduler_renewal_failed epoch={} error={error}", lease.epoch)),
                    Err(_) => continue,
                }
            }
        }
    }
}
