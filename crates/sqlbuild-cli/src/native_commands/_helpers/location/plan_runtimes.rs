//! A location's plan runtimes, shared by its plan slots: a slot plans in one, and a group plan also borrows the idle ones, so a location never runs more planning runtimes than it has slots.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

use tokio::sync::{Notify, mpsc};

use crate::native_commands::models::{
    HeldRuntimes, LentRuntimes, LocationRuntimeRequest, PlanRuntime, PlanRuntimes, PollingSlot,
};

/// The serving location's plan runtimes; one location serves one target.
pub(crate) static PLAN_RUNTIMES: PlanRuntimes = PlanRuntimes {
    idle: Mutex::new(Vec::new()),
    returned: Notify::const_new(),
    slots: AtomicUsize::new(0),
    polling: AtomicUsize::new(0),
};

/// Make `runtimes` all of `pool`'s runtimes, every one idle, each in the slot of its place, so the first is lent first and a plan goes to the runtime most likely to have compiled the published version; the pool lets them go when the returned hold ends.
pub(crate) fn hold_runtimes(
    pool: &PlanRuntimes,
    runtimes: Vec<mpsc::Sender<LocationRuntimeRequest>>,
) -> HeldRuntimes<'_> {
    pool.slots.store(runtimes.len(), Ordering::SeqCst);
    *pool.idle.lock().unwrap_or_else(PoisonError::into_inner) = runtimes
        .into_iter()
        .enumerate()
        .map(|(slot, requests)| PlanRuntime { slot, requests })
        .rev()
        .collect();
    HeldRuntimes { pool }
}

/// The lowest-slot runtime of `pool`, once one is idle.
pub(crate) async fn lend_runtime(pool: &PlanRuntimes) -> LentRuntimes<'_> {
    loop {
        let returned = pool.returned.notified();
        tokio::pin!(returned);
        returned.as_mut().enable();
        let lent: LentRuntimes<'_> = borrow_idle(pool, 1);
        if !lent.runtimes.is_empty() {
            return lent;
        }
        returned.await;
    }
}

/// Up to `most` of `pool`'s idle runtimes, lowest slots first, without waiting for any.
pub(crate) fn borrow_idle(pool: &PlanRuntimes, most: usize) -> LentRuntimes<'_> {
    let mut idle = pool.idle.lock().unwrap_or_else(PoisonError::into_inner);
    let kept: usize = idle.len().saturating_sub(most);
    let runtimes = idle.split_off(kept);
    LentRuntimes { pool, runtimes }
}

/// Count a slot's poll for work in `pool` until the returned poll ends, so a group plan expects the slot's runtime back.
pub(crate) fn start_polling(pool: &PlanRuntimes) -> PollingSlot<'_> {
    pool.polling.fetch_add(1, Ordering::SeqCst);
    PollingSlot { pool }
}
