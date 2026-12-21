/// Immutable Docker image identities use the full SHA-256 hexadecimal digest.
pub(super) const IMAGE_ID_HEX_LENGTH: usize = 64;
/// How often a supervisor shutting down re-reads when a stopping worker's Python steps reach the end of their grace.
pub(super) const STOPPING_CHECK_INTERVAL: std::time::Duration = std::time::Duration::from_secs(1);
