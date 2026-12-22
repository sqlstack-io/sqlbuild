use std::path::PathBuf;
/// Who a republish is requested as; the key never appears in diagnostics. `Session` calls without credentials when nobody is signed in to `server`.
pub(crate) enum RepublishCaller {
    Key { server: String, key: String },
    Session { server: String, ca: Option<PathBuf> },
}

impl std::fmt::Debug for RepublishCaller {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Key { server, .. } => formatter
                .debug_struct("Key")
                .field("server", server)
                .finish_non_exhaustive(),
            Self::Session { server, ca } => formatter
                .debug_struct("Session")
                .field("server", server)
                .field("ca", ca)
                .finish(),
        }
    }
}
/// What `dev` last asked its location: the foreground warehouse verdict and how many recompiles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DevControlState {
    /// `None` until `dev` reports its foreground connection; outside `dev`, always connected.
    pub warehouse: Option<bool>,
    pub recompiles: u64,
    /// How many of those recompiles also call every discover function again, as `r` and the republish API do.
    pub rediscovers: u64,
}
/// The location's generation lookups: the last generation it got, and how many failed in a row since. It reports a failed load once per streak, at `LOOKUP_FAILURES_REPORTED`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GenerationLookups {
    failures: u32,
    last: Option<i64>,
}

impl GenerationLookups {
    /// Count one failed lookup; true for the one to report.
    pub fn failed(&mut self) -> bool {
        self.failures += 1;
        self.failures == crate::location::constants::LOOKUP_FAILURES_REPORTED
    }

    /// A lookup answered with `generation`: the streak ends.
    pub fn answered(&mut self, generation: i64) {
        self.failures = 0;
        self.last = Some(generation);
    }

    /// The generation after the last one the location got, or the first: the one it can't load.
    #[must_use]
    pub fn next_generation(self) -> i64 {
        self.last.map_or(1, |generation| generation + 1)
    }
}

/// The location's failed work requests in a row: a hash of the reason it last logged and when the streak began. It logs each new reason once, and the end of the streak once.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WorkRefusals {
    reason: Option<u64>,
    since: Option<tokio::time::Instant>,
}

impl WorkRefusals {
    /// Count one failed request at `now` for `reason`; true when the reason differs from the one last logged.
    pub(crate) fn failed(&mut self, reason: &str, now: tokio::time::Instant) -> bool {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        reason.hash(&mut hasher);
        let reason: u64 = hasher.finish();
        self.since.get_or_insert(now);
        if self.reason == Some(reason) {
            return false;
        }
        self.reason = Some(reason);
        true
    }

    /// Count one accepted request at `now`; how long the streak it ends lasted, if one did.
    pub(crate) fn accepted(&mut self, now: tokio::time::Instant) -> Option<std::time::Duration> {
        self.reason = None;
        self.since.take().map(|since| now - since)
    }
}
