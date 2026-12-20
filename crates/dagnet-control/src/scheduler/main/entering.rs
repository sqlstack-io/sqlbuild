//! Report the scheduler step a task enters to the watchdog that renews its lease.

use crate::scheduler::_helpers::progress::PROGRESS;
use crate::scheduler::models::{SchedulerLease, SchedulerProgress};

/// Tell the watchdog of this task, if it has one, that it now runs `step` holding `lease`.
pub fn entering(step: &'static str, lease: Option<&SchedulerLease>) {
    let _ = PROGRESS.try_with(|sender| sender.send_replace(SchedulerProgress::new(step, lease)));
}
