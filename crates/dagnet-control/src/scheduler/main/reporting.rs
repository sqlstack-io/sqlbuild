//! Run a scheduler task under the watchdog that renews its lease.

use std::future::Future;

use tokio::sync::watch;

use crate::scheduler::_helpers::progress::PROGRESS;
use crate::scheduler::models::SchedulerProgress;

/// Run `work` reporting the steps it enters on `progress`; the scope itself, so the scheduler's cycle future is not copied onto the stack once more.
pub fn reporting<T>(
    progress: watch::Sender<SchedulerProgress>,
    work: impl Future<Output = T>,
) -> impl Future<Output = T> {
    PROGRESS.scope(progress, work)
}
