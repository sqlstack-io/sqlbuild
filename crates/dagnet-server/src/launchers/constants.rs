/// Immutable Docker image identities use the full SHA-256 hexadecimal digest.
pub(super) const IMAGE_ID_HEX_LENGTH: usize = 64;
/// How often a supervisor shutting down re-reads when a stopping worker's Python steps reach the end of their grace.
pub(super) const STOPPING_CHECK_INTERVAL: std::time::Duration = std::time::Duration::from_secs(1);
/// The launches a run gets when each stops before its worker's container starts, as when the scheduler loses its lease or the server stops mid-launch; the run fails once the last is interrupted too.
pub const INTERRUPTED_LAUNCH_LIMIT: u32 = 3;
/// The least time between two prunes of one location's copies.
pub(super) const PRUNE_INTERVAL_SECONDS: u64 = 60 * 60;

/// The keys the scheduler ends a run under, after its worker stopped or was stopped without ending it, taking the end's event ID from them under the run's claim.
pub const UNREPORTED_END_KEYS: [&str; 2] = ["local-exit", "local-shutdown"];

/// A scheduler cycle longer than this, half the lease, is a real overrun and is logged with its phase timings.
pub(super) const SLOW_SCHEDULER_CYCLE: std::time::Duration = std::time::Duration::from_secs(
    dagnet_control::scheduler::constants::LEASE_TTL_SECONDS.unsigned_abs() / 2,
);
/// How long a local launcher's executable may take to name its version when the server opens.
pub(super) const VERSION_CHECK_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);
