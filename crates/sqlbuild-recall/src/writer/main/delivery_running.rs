//! `delivery_running`: whether a Recall delivery thread of this process has not finished.

use std::sync::atomic::Ordering;

use crate::writer::_helpers::delivery::LIVE_DELIVERIES;

/// Whether a delivery thread still runs, as one does after closing gave up at the shutdown deadline; it may still call into the store's client.
#[must_use]
pub fn delivery_running() -> bool {
    LIVE_DELIVERIES.load(Ordering::SeqCst) > 0
}
