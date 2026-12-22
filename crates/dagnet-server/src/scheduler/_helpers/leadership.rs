//! Renew independently of the work, but never indefinitely on behalf of a stalled step.
use crate::scheduler::types::SchedulerHost;

use crate::health::models::ServerHealth;
use crate::scheduler::constants::STEP_TIMEOUT;
use dagnet_control::scheduler::constants::RENEW_INTERVAL_SECONDS;

use crate::scheduler::models::LeaseRenewal;
use dagnet_control::scheduler::main::reporting::reporting;
use dagnet_control::scheduler::models::SchedulerProgress as Progress;
use dagnet_store::store::errors::ControlError;
use std::time::Duration;
use tokio::sync::watch;
use tokio::time::Instant;

/// Dropping the loop also aborts its renewal task, including on shutdown or panic.
pub(crate) async fn supervise<H: SchedulerHost>(
    store: LeaseRenewal,
    (initial, health): (Progress, Option<ServerHealth>),
    cycles: impl Future<Output = Result<(), ControlError>>,
) -> Result<Option<Progress>, ControlError> {
    let (progress, steps) = watch::channel(initial);
    let mut renewal = tokio::task::JoinSet::new();
    renewal.spawn(maintain::<H>(store, steps, health));
    tokio::select! {
        biased;
        result = renewal.join_next() => match result {
            Some(Ok(Some(step))) => Ok(Some(step)),
            Some(Err(error)) => Err(error.into()),
            _ => Err(ControlError::Invalid("scheduler renewal stopped".into())),
        },
        result = reporting(progress, cycles) => result.map(|()| None),
    }
}

async fn maintain<H: SchedulerHost>(
    store: LeaseRenewal,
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
                match tokio::time::timeout_at(deadline, store.renew(lease)).await {
                    Ok(Ok(_)) => if let Some(health) = &health {
                        health.note_lease(Some(Instant::now()));
                    },
                    Ok(Err(error)) => H::log(&format!("scheduler_renewal_failed epoch={} error={error}", lease.epoch)),
                    Err(_) => continue,
                }
            }
        }
    }
}
