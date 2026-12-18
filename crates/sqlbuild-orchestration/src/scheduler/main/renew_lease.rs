//! A paused or superseded scheduler cannot renew an expired fence, and a healthy one renews however busy the writer is.

use crate::liveness::models::Liveness;
use crate::scheduler::constants::SLOW_RENEWAL;
use crate::scheduler::models::SchedulerLease;
use crate::store::errors::ControlError;

/// Renewal preserves the epoch; only takeover allocates a new epoch. On PostgreSQL the renewal is one statement on the store's lease session, outside the pool and the writer lock, so ordinary writes holding the writer never make a healthy scheduler's lease lapse; the row lock alone orders it with a takeover, and it reads the database clock as `refresh_clock` does. A SQLite store has one writer, so a renewal there takes its turn. A renewal still waiting after `SLOW_RENEWAL` logs what it waits on, and a lost lease logs how late its renewal came.
pub async fn renew_lease(
    store: impl Into<Liveness>,
    lease: &SchedulerLease,
) -> Result<SchedulerLease, ControlError> {
    let store = store.into();
    let renewal = store.renew(lease);
    tokio::pin!(renewal);
    tokio::select! {
        biased;
        renewed = &mut renewal => renewed,
        () = tokio::time::sleep(SLOW_RENEWAL) => {
            store.log_slow_renewal(lease, SLOW_RENEWAL);
            renewal.await
        }
    }
}
