//! Bounds on what one sensor tick reads, requests and waits for.

pub(crate) const EXECUTION_NODE_BATCH_SIZE: usize = 500;
/// Snapshot reads bind one variable per source plus the snapshot ID, below SQLite's 32,766 limit.
pub(crate) const SOURCE_BASELINE_BATCH_SIZE: usize = 8192;
/// Runs, nodes, checks or sources one tick reads while it looks for an event.
pub(crate) const EVENT_PAGE_SIZE: usize = 100;
/// How long past its timeout a sensor's location work may wait to be claimed and answered.
pub(crate) const SENSOR_WORK_GRACE_SECONDS: i64 = 300;
pub(crate) const SOURCE_NODE_KIND: &str = "source";
pub(crate) const TIMESTAMP_VALUE_KIND: &str = "timestamp";
pub const MAX_SENSOR_RUN_REQUESTS: usize = 100;
/// The most events from while a sensor was paused that are counted; more show as that many and more.
pub(crate) const BACKLOG_COUNT_LIMIT: usize = 1000;
/// Events `sqb sensor try` lists at most.
pub(crate) const MAX_TRIAL_EVENTS: usize = 100;
/// The runtime request key of `sqb sensor try`: `{"try_sensor": SensorTrial}`.
pub const TRY_SENSOR_REQUEST: &str = "try_sensor";
/// The rows `node_event` reads: started nodes and checks of job runs, not of group runs.
pub(crate) const NODE_EVENT_ROWS: &str = " AND n.started_at IS NOT NULL AND r.kind<>'group'";
/// The rows `check_event` reads: checks, audits and SQL tests of job, job-group and manual build runs, including those a run selected, which it records as nodes; a build's request stores no `command`, and other ad-hoc commands, such as a worker's `sqb test` or `sqb audit`, are development commands.
pub(crate) const CHECK_EVENT_ROWS: &str = " AND (r.kind<>'adhoc' OR r.request_json ->> 'command' IS NULL) AND (n.kind='check' OR n.node_key LIKE 'audit:%' OR n.node_key LIKE 'sql_test:%' OR n.node_key LIKE 'check:%')";
/// The key prefixes of checks, audits and SQL tests, whether a run recorded them as checks or as selected nodes.
pub(crate) const CHECK_KEY_PREFIXES: [&str; 3] = ["audit:", "sql_test:", "check:"];
/// The `sqb_run_nodes.kind` of a check a run didn't select.
pub(crate) const CHECK_ROW_KIND: &str = "check";
/// The longest one call of a sensor's function may take: a running sensor holds its location's other sensors, plans and sync until it returns.
pub const MAX_SENSOR_TIMEOUT_SECONDS: u32 = 600;
