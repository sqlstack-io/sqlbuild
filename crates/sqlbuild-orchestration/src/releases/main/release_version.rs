//! The release this process runs, which it records on control events and names on every machine request.

use crate::releases::_helpers::release_cell::RELEASE_VERSION;
#[cfg(test)]
use crate::releases::constants::TEST_RELEASE;

/// This process's release, once its release crate named it. Unit tests name one before any client or server reads it, so every test's clients and servers agree.
pub(crate) fn release_version() -> Option<&'static str> {
    #[cfg(test)]
    RELEASE_VERSION.get_or_init(|| TEST_RELEASE);
    RELEASE_VERSION.get().copied()
}
