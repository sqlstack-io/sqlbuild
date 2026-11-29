//! Refresh pacing and the size above which a state change is announced without its states.

use std::time::Duration;

/// Coalesce the change signals of a burst, such as a run's events, into one store read.
pub const NODE_STATES_DEBOUNCE: Duration = Duration::from_millis(500);
/// A change touching more nodes than this sends `full: true`, and clients refetch the states.
pub const MAX_PUSHED_NODE_STATES: usize = 2_000;
/// Person reads this server authorizes at once; each holds every node key of the snapshot while it runs.
pub(crate) const CONCURRENT_AUTHORIZATIONS: usize = 2;
/// Pending state updates a slow change stream may fall behind before it is told to refetch.
pub(crate) const NODE_STATE_UPDATES: usize = 256;
/// The longest reason a failing changed build reports, in characters.
pub const MAX_FAILING_REASON_CHARS: usize = 2_000;
/// Hex characters of the body digest a check list's entity tag carries.
pub(crate) const CHECKS_TAG_DIGEST_CHARS: usize = 32;
