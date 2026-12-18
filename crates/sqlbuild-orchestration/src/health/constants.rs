//! Health pacing, and the names and sentences the health report uses.

use std::time::Duration;

/// How often each server checks its control database, and how often clients should ask again while it is down.
pub const HEALTH_PROBE_INTERVAL: Duration = Duration::from_secs(10);
/// How long each of the probe's reads waits for the control database: longer than a pool wait, so a full pool still reports itself as full, and far shorter than a statement's limit, so a database that stops answering shows in health within a minute.
pub(crate) const HEALTH_PROBE_ANSWER_LIMIT: Duration = Duration::from_secs(45);
/// How long the probe's own connection waits to learn why the pool's wait ran out.
pub(crate) const DIAGNOSIS_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// The failed requests a component keeps for administrators.
pub(crate) const KEPT_REQUEST_IDS: usize = 5;

pub(crate) const CONTROL_DATABASE_NAME: &str = "Control database";
pub(crate) const SCHEDULER_NAME: &str = "Scheduler";
/// The worker launcher's row in the health report.
pub(crate) const LAUNCHER_NAME: &str = "Worker launcher";
pub(crate) const SERVER_NAME: &str = "Server";
/// The control database's reason before this server has reached it.
pub(crate) const CONNECTING: &str = "Connecting to the control database";
/// The scheduler's reason before its first cycle.
pub(crate) const SCHEDULER_STARTING: &str = "Starting";
/// What any part that reads the control database says while it can't.
pub(crate) const WAITING_FOR_DATABASE: &str = "Waiting for the control database";

/// How long an API request takes before the server logs where its time went, unless the server config sets `slow_request_ms`.
pub const DEFAULT_SLOW_REQUEST: Duration = Duration::from_secs(1);
/// How long an API request takes before the server records it in Recall's `server_requests`, unless the server config sets `server_request_threshold_ms`; the control database also serves every page, so it keeps only slow requests.
pub const DEFAULT_SERVER_REQUEST_THRESHOLD: Duration = Duration::from_secs(1);
/// Recorded requests waiting for the server's Recall writer; a request recorded while it is full is dropped and counted.
pub(crate) const SERVER_REQUEST_QUEUE: usize = 1024;
/// Recorded requests the writer stores in one control database transaction.
pub(crate) const SERVER_REQUEST_BATCH: usize = 256;
/// How long a stopping server waits for its Recall writer to store the requests still queued before it stops the writer, which drops and logs the rest.
pub(crate) const SERVER_REQUEST_DRAIN: Duration = Duration::from_secs(10);
/// Why the requests a stopped Recall writer had not stored were dropped.
pub(crate) const SERVER_STOPPED_REASON: &str = "the server stopped before storing them";
/// Days the control database keeps recorded requests, unless `[retention] server_request_days` is set.
pub(crate) const DEFAULT_SERVER_REQUEST_DAYS: u16 = 30;

/// A minute in which some control database writer waited this long for its turn is logged as a writer summary.
pub(crate) const CONTENDED_WRITER_WAIT: std::time::Duration = std::time::Duration::from_secs(1);
/// How often the server logs its writer summary while writers are contended.
pub(crate) const WRITER_SUMMARY_SECONDS: u64 = 60;
/// The operations a logged writer summary lists, those that waited and held longest.
pub(crate) const WRITER_SUMMARY_LOGGED_OPERATIONS: usize = 5;
/// Set to `1` to stop and roll back a control-store writer over its budget.
pub(crate) const WRITER_CUTOFF_VARIABLE: &str = "SQLBUILD_WRITER_CUTOFF";
