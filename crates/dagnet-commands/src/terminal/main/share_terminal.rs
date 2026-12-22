use crate::terminal::_helpers::stream::TERMINAL_SHARED;
use std::sync::atomic::Ordering;
/// A child interpreter now writes to this terminal; later writes clear its spinner line first.
pub fn share_terminal() {
    TERMINAL_SHARED.store(true, Ordering::Relaxed);
}
