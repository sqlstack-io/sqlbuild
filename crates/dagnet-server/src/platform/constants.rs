/// How long maintenance waits between passes, and so before it retries a step that failed.
pub(crate) const MAINTENANCE_INTERVAL: std::time::Duration = std::time::Duration::from_secs(30);
/// Location work past its expiry, and instances unseen for this long, are pruned.
pub const LOCATION_RETENTION_DAYS: i64 = 7;

/// Sensor evaluations older than this are pruned, except each sensor's latest attempt.
pub const SENSOR_EVALUATION_RETENTION_DAYS: i64 = 7;

/// Bounded retention deletions per transaction.
pub(crate) const HEARTBEAT_PAGE: usize = 1000;
/// Old evaluation phases go once a later attempt of the same sensor exists.
pub(crate) const SENSOR_EVALUATIONS: &str = "DELETE FROM {prefix}sensor_evaluation_events WHERE event_id IN (SELECT e.event_id \
    FROM {prefix}sensor_evaluation_events e WHERE e.occurred_at<$1 AND EXISTS (SELECT 1 \
    FROM {prefix}sensor_evaluation_events later WHERE later.trigger_id=e.trigger_id \
    AND later.phase='requested' AND later.occurred_at>e.occurred_at) \
    ORDER BY e.occurred_at LIMIT $2) RETURNING event_id";

/// Expired location work goes first, then instances that no remaining work names.
pub(crate) const LOCATION_WORK: &str = "DELETE FROM {prefix}location_work WHERE request_id IN (SELECT request_id \
    FROM {prefix}location_work WHERE expires_at<$1 ORDER BY expires_at LIMIT $2) RETURNING request_id";
pub(crate) const LOCATION_INSTANCES: &str = "DELETE FROM {prefix}location_instances WHERE last_seen_at<$1 AND instance_id IN (SELECT i.instance_id \
    FROM {prefix}location_instances i WHERE i.last_seen_at<$1 AND NOT EXISTS (SELECT 1 \
    FROM {prefix}location_work w WHERE w.session_id=i.instance_id) \
    ORDER BY i.last_seen_at LIMIT $2) RETURNING instance_id";
/// A claimed plan fails once its location has reported no progress on it for this long.
pub const PLAN_PROGRESS_SILENCE_SECONDS: i64 = 30;
/// A claimed republish fails once its location has reported no progress on it for this long.
pub const REPUBLISH_PROGRESS_SILENCE_SECONDS: i64 = 60;
/// How often a location reports progress on a claimed plan or republish.
pub const WORK_PROGRESS_INTERVAL: std::time::Duration =
    dagnet_store::store::constants::LONG_WRITER_HOLD;
/// Stalled requests failed per write.
pub const STALLED_WORK_PAGE: i64 = 100;
/// Selects the columns `StoredLocationWork` reads from `location work w`, without `stalled`.
pub(crate) const STORED_WORK_SELECT: &str = "SELECT w.request_json, w.requested_by, w.requested_at, \
     w.expires_at, w.generation, w.claim_id, w.session_id, w.claimed_until, w.result_json, \
     w.completed_at, w.last_progress_at, w.progress_step";
/// The longest a single progress report may take before the location sends the next one.
pub(crate) const WORK_PROGRESS_REQUEST_TIMEOUT: std::time::Duration =
    std::time::Duration::from_secs(4);
/// The longest progress step the server keeps, in characters.
pub(crate) const MAX_PROGRESS_STEP_CHARS: usize = 200;
/// How long a location follows its change feed for queued work before it reconnects.
pub(crate) const WORK_WAKE_STREAM: std::time::Duration = std::time::Duration::from_secs(600);
/// The change feed topics after which a location asks for work at once: work was queued, or the feed may have missed some.
pub(crate) const WORK_WAKE_TOPICS: [&str; 2] = ["location_work", "all"];
/// Plans one poll may name as held, the most plan slots a location runs.
pub const HELD_PLAN_LIMIT: usize = 32;
/// An unfinished plan no one has read for this long is cancelled; background browser tabs read about once a minute.
pub(crate) const PLAN_UNREAD_SECONDS: i64 = 90;
/// An unfinished plan whose requester left its page this long ago, and has not read it since, is cancelled.
pub(crate) const PLAN_LEFT_SECONDS: i64 = 30;
/// The step unclaimed work reports.
pub(crate) const UNCLAIMED_STEP: &str = "Waiting for the location to take it";

/// How long a publication waits for the server, which stores a large snapshot well past 30 s.
pub(crate) const PUBLISH_TIMEOUT_SECONDS: u64 = 300;
