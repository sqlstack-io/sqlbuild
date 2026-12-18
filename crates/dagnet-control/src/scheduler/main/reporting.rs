//! Run a scheduler task under the watchdog that renews its lease.

use std::future::Future;

use tokio::sync::watch;

use crate::scheduler::_helpers::progress::PROGRESS;
use crate::scheduler::models::SchedulerProgress;

/// Run `work` reporting the steps it enters on `progress`.
pub async fn reporting<T>(
    progress: watch::Sender<SchedulerProgress>,
    work: impl Future<Output = T>,
) -> T {
    PROGRESS.scope(progress, work).await
}
