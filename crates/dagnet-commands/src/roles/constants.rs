/// Printed when opening the control store starts.
pub const OPENING_STORE: &str = "Opening control store...\n";
/// Printed when the control store is open.
pub const STORE_READY: &str = "Control store ready\n";
/// The first wait before opening an unreachable control store again; each retry doubles it up to `STORE_RETRY_MAX`.
pub(crate) const STORE_RETRY_FIRST: std::time::Duration = std::time::Duration::from_secs(1);
pub(crate) const STORE_RETRY_MAX: std::time::Duration = std::time::Duration::from_secs(30);
/// What a second signal during worker shutdown prints before it kills the workers.
pub(crate) const FORCED_WORKER_STOP: &str =
    "Stopping now: killing the workers' process groups instead of waiting for them\n";
pub(crate) const SERVER_COMMAND: &str = "server";

pub const SCHEDULER_COMMAND: &str = "scheduler";

pub const ADMIN_COMMAND: &str = "admin";

/// How long `admin` opens its store in silence; a migration or a busy store takes longer.
pub(crate) const ADMIN_OPEN_NOTICE: std::time::Duration = std::time::Duration::from_secs(1);
/// Each worker's stack on runtimes that run the scheduler loop, whose debug launch path needs 1.7 MiB.
pub(crate) const SCHEDULER_THREAD_STACK: usize = 8 << 20;
