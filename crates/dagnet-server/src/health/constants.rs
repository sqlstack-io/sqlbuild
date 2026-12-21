//! Health pacing, and the names and sentences the health report uses.

use std::time::Duration;

/// How often each server checks its control database, and how often clients should ask again while it is down.
pub const HEALTH_PROBE_INTERVAL: Duration = Duration::from_secs(10);
/// The failed requests a component keeps for administrators.
pub(crate) const KEPT_REQUEST_IDS: usize = 5;

pub(crate) const CONTROL_DATABASE_NAME: &str = "Control database";
pub(crate) const SCHEDULER_NAME: &str = "Scheduler";
/// The worker launcher's row in the health report.
pub(crate) const LAUNCHER_NAME: &str = "Worker launcher";
pub(crate) const SERVER_NAME: &str = "Server";
/// The control database's reason before this server has reached it.
pub const CONNECTING: &str = "Connecting to the control database";
/// The scheduler's reason before its first cycle.
pub(crate) const SCHEDULER_STARTING: &str = "Starting";
/// A location instance unseen for longer than this cannot take a plan; locations report every 30 seconds.
pub const LOCATION_SILENCE_SECONDS: i64 = 90;
/// How long a stopping server waits for its request writer to store the requests still queued before it stops the writer, which drops and logs the rest.
pub(crate) const SERVER_REQUEST_DRAIN: Duration = Duration::from_secs(10);
/// How long each of the probe's reads waits for the control database: longer than a pool wait, so a full pool still reports itself as full, and far shorter than a statement's limit, so a database that stops answering shows in health within a minute.
pub const HEALTH_PROBE_ANSWER_LIMIT: Duration = Duration::from_secs(45);
/// How long the probe's own connection waits to learn why the pool's wait ran out.
pub(crate) const DIAGNOSIS_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// A SQLite WAL reset waits this long for readers while holding the write lock, then retries later.
pub(crate) const CHECKPOINT_READER_WAIT_MS: u64 = 200;
/// Free pages, as a share of the SQLite file, above which pruning returns the space to the disk.
pub(crate) const SQLITE_RECLAIM_FREE_SHARE: f64 = 0.25;
/// Free pages below this are not worth reclaiming, whatever their share.
pub(crate) const SQLITE_RECLAIM_MIN_FREE_PAGES: i64 = 1024;
/// Free pages one incremental vacuum step returns to the disk.
pub(crate) const SQLITE_RECLAIM_STEP_PAGES: i64 = 4096;
/// SQLite's `auto_vacuum` value for incremental mode.
pub(crate) const SQLITE_AUTO_VACUUM_INCREMENTAL: i64 = 2;
/// How long maintenance waits between passes, and so before it retries a step that failed.
pub(crate) const MAINTENANCE_INTERVAL: std::time::Duration = std::time::Duration::from_secs(30);
