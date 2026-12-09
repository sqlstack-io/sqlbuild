//! The release recorded on control events and named on every machine request; only the release crates know it.

use std::sync::OnceLock;

pub(crate) static RELEASE_VERSION: OnceLock<&'static str> = OnceLock::new();

/// The release unit tests' clients and servers run, which a test's own requests name too.
#[cfg(test)]
pub(crate) const TEST_RELEASE: &str = "0.0.0-test";

/// This process's release, once its release crate named it. Unit tests name one before any client or server reads it, so every test's clients and servers agree.
pub(crate) fn release_version() -> Option<&'static str> {
    #[cfg(test)]
    RELEASE_VERSION.get_or_init(|| TEST_RELEASE);
    RELEASE_VERSION.get().copied()
}
