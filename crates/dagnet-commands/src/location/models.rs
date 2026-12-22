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
