//! `delivered_scheduler_events`: the delivered scheduler event types, quoted for an SQL `IN` list.

use crate::run_core::runs::constants::DELIVERED_SCHEDULER_EVENTS;

/// The delivered scheduler event types, quoted for an SQL `IN` list.
pub(crate) fn delivered_scheduler_events() -> String {
    DELIVERED_SCHEDULER_EVENTS
        .map(|kind| format!("'{kind}'"))
        .join(",")
}
