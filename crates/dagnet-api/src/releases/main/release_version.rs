//! The release this process runs, once its hosting release crate named it.

use crate::releases::_helpers::release_cell::RELEASE_VERSION;

/// This process's release, or `None` before its release crate named one.
#[must_use]
pub fn release_version() -> Option<&'static str> {
    RELEASE_VERSION.get().copied()
}
