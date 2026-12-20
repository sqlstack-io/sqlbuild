//! Where the hosting release crate names this process's release, once.

use std::sync::OnceLock;

/// Named once by the hosting release crate; only the release crates know it.
pub(crate) static RELEASE_VERSION: OnceLock<&'static str> = OnceLock::new();
