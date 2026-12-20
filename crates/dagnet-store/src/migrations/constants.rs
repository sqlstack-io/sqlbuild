//! What a store records once its single-version history has handed over to per-component versions.

/// The history checksum of a store at the history's last version, whose components carry their own checksums.
pub const HISTORY_COMPLETE: &str = "components";
