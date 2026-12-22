use std::time::Duration;
/// How often a worker sends its heartbeat.
pub(crate) const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(10);
/// How long a supervisor waits after SIGTERM before it kills a worker with no Python step reported stopping.
pub const STOP_WAIT: Duration = Duration::from_secs(60);
/// The server stops a worker whose run it hasn't had a heartbeat from for this long, and only then releases the run's claims.
pub const WORKER_SILENCE_LIMIT: Duration = Duration::from_secs(600);
