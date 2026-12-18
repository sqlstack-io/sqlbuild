//! Compound scheduler return values.

use crate::scheduler::models::{SchedulerCycle, SchedulerLease};
use crate::store::errors::ControlError;
use crate::store::models::ControlStore;

/// Physical process ownership survives leadership loss, but durable writes require a live fence.
pub trait RunLauncher {
    /// Report a new unit of work within a poll that may inspect many workers.
    fn entering(&self, step: &'static str, lease: Option<&SchedulerLease>) {
        crate::scheduler::_helpers::leadership::entering(step, lease);
    }

    fn poll(
        &mut self,
        store: &ControlStore,
        lease: Option<&SchedulerLease>,
    ) -> impl Future<Output = Result<(), ControlError>> + Send;

    fn shutdown(
        &mut self,
        store: &ControlStore,
        lease: Option<&SchedulerLease>,
    ) -> impl Future<Output = Result<(), ControlError>> + Send;

    /// Hears each completed cycle, with its phase timings, before the launcher polls.
    fn cycled(&mut self, _cycle: &SchedulerCycle) {}

    /// Hears each transient store failure or lost lease the scheduler retries instead of stopping.
    fn retrying(&mut self, _error: &ControlError) {}
}

/// The stored scheduler lease's holder, epoch and end.
pub(crate) type StoredLease = (uuid::Uuid, i64, chrono::DateTime<chrono::Utc>);
