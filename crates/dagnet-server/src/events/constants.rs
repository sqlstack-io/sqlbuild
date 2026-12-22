/// A server is listed while its newest heartbeat is at most this old: several missed 30-second check-ins.
pub(crate) const SERVER_LISTED_SECONDS: i64 = 300;

pub(crate) const PLATFORM_EVENT_PAGE_SIZE: i64 = 100;

/// A platform observation's time is rounded down to this window; a heartbeat is one fact per window.
pub const OBSERVATION_WINDOW_SECONDS: i64 = 30;

/// The newest `trigger_skipped` events the live problems read; each trigger counts once.
pub(crate) const SKIPPED_TRIGGER_EVENTS: i64 = 200;
