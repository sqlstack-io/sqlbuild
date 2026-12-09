//! The release recorded on control events and named on every machine request; only the release crates know it.

use std::sync::OnceLock;

pub(crate) static RELEASE_VERSION: OnceLock<&'static str> = OnceLock::new();

/// This process's release, once its release crate named it. Unit tests name one before any client or server reads it, so every test's clients and servers agree.
pub(crate) fn release_version() -> Option<&'static str> {
    #[cfg(test)]
    RELEASE_VERSION.get_or_init(|| "0.0.0-test");
    RELEASE_VERSION.get().copied()
}
