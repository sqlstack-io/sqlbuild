//! The scheduler step each task reports to the watchdog that renews its lease.

use tokio::sync::watch;

use crate::scheduler::models::SchedulerProgress;

tokio::task_local! {
    pub(crate) static PROGRESS: watch::Sender<SchedulerProgress>;
}
