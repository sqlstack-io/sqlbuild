//! Bounds shared by the platform event reader and webhook dispatcher.

/// Operator-owned delivery endpoint; never inherited by project workers or printed in logs.
pub const PLATFORM_WEBHOOK_VARIABLE: &str = "SQLBUILD_PLATFORM_WEBHOOK_URL";

pub(crate) const PLATFORM_EVENT_PAGE_SIZE: i64 = 100;

/// A run-failure event names at most this many failed nodes and reports the full count beside them.
pub(crate) const RUN_FAILURE_NODE_LIMIT: i64 = 20;

/// Replica heartbeats older than this are pruned; a day's date-scoped invocation is complete by then.
pub(crate) const HEARTBEAT_RETENTION_DAYS: i64 = 2;

/// A server is listed while its newest heartbeat is at most this old: several missed 30-second check-ins.
pub(crate) const SERVER_LISTED_SECONDS: i64 = 300;

/// Platform alerts older than this are pruned; a condition still present then is recorded again.
pub(crate) const PLATFORM_ALERT_RETENTION_DAYS: i64 = 30;

/// Location work past its expiry, and instances unseen for this long, are pruned.
pub(crate) const LOCATION_RETENTION_DAYS: i64 = 7;

/// Sensor evaluations older than this are pruned, except each sensor's latest attempt.
pub(crate) const SENSOR_EVALUATION_RETENTION_DAYS: i64 = 7;

/// Bounded retention deletions per transaction.
pub(crate) const HEARTBEAT_PAGE: usize = 1000;

/// A plan document larger than this is refused by the server and replaced by an error on the location.
pub const PLAN_DOCUMENT_BYTES: usize = 8 * 1024 * 1024;
/// The most rows one preview a person requests reads.
pub(crate) const MAX_PREVIEW_ROWS: u32 = 1_000;
/// The most diff text a plan may store apart from its document, as JSON.
pub const PLAN_DIFF_BYTES: usize = 56 * 1024 * 1024;
/// Plan diffs stored per insert statement.
pub(crate) const PLAN_DIFF_INSERT_ROWS: usize = 200;

/// The plan document's field holding how long each planning step took.
pub(crate) const PLAN_TIMINGS_KEY: &str = "timings";
/// A group plan's field listing each member's plan, in the group's order.
pub const PLAN_MEMBERS_KEY: &str = "members";
/// Between a group plan member's name and a model's in the key its diff is stored under; a job name never holds it.
pub const PLAN_MEMBER_DIFF_SEPARATOR: char = '\t';
/// The location runtime request key of a group plan: `{"group_plan": {"copy", "version", "consumption", "project_dir", "target", "members"}}`, each member a plan request's `job`, `argv`, `select`, `jobs`, `given` and `upstream`.
pub const GROUP_PLAN_REQUEST: &str = "group_plan";
/// The key of the line a location runtime writes as a plan starts each step, `{"plan_progress": {"step"}}`, and as a group plan starts each member, `{"plan_progress": {"member", "of", "job"}}`.
pub const PLAN_PROGRESS_KEY: &str = "plan_progress";
/// The key of the line a location runtime writes as it starts sending a compiled generation to the server, before the publication's reply.
pub const PUBLISH_PROGRESS_KEY: &str = "publish_progress";

/// How long a location may hold a plan before another instance may claim it.
pub(crate) const PLAN_LEASE_SECONDS: i64 = 300;
/// A slot can wait for a refresh and then need its own transfer. Both must fit inside the plan lease.
pub const PREVIEW_COPY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(120);
/// How long a location holds other work; a sensor's holds twice its function's timeout, leaving half to report.
pub(crate) const WORK_LEASE_SECONDS: i64 = 60;
/// How long a location follows its change feed for queued work before it reconnects.
pub(crate) const WORK_WAKE_STREAM: std::time::Duration = std::time::Duration::from_secs(600);
/// The change feed topics after which a location asks for work at once: work was queued, or the feed may have missed some.
pub(crate) const WORK_WAKE_TOPICS: [&str; 2] = ["location_work", "all"];

/// A plan nobody claims or finishes by then is reported as expired.
pub(crate) const PLAN_EXPIRY_SECONDS: i64 = 600;

/// Unfinished plans one target accepts across everyone, well above the plans a location runs at once, so a busy target queues a plan instead of refusing it; each person may have one.
pub(crate) const PLAN_QUEUE_LIMIT: i64 = 20;

/// Plans one poll may name as held, the most plan slots a location runs.
pub(crate) const HELD_PLAN_LIMIT: usize = 32;

/// The most health observations a read keeps, newest first.
pub(crate) const RECENT_HEALTH_LIMIT: usize = 100;

/// A location instance unseen for longer than this cannot take a plan; locations report every 30 seconds.
pub(crate) const LOCATION_SILENCE_SECONDS: i64 = 90;
/// The failing locations the watchdog records in one writer turn.
pub(crate) const FAILING_LOCATION_PAGE: usize = 10;
/// A claimed plan fails once its location has reported no progress on it for this long.
pub(crate) const PLAN_PROGRESS_SILENCE_SECONDS: i64 = 30;
/// A claimed republish fails once its location has reported no progress on it for this long.
pub(crate) const REPUBLISH_PROGRESS_SILENCE_SECONDS: i64 = 60;
/// How often a location reports progress on a claimed plan or republish.
pub const WORK_PROGRESS_INTERVAL: std::time::Duration =
    dagnet_store::store::constants::LONG_WRITER_HOLD;
/// The longest a single progress report may take before the location sends the next one.
pub(crate) const WORK_PROGRESS_REQUEST_TIMEOUT: std::time::Duration =
    std::time::Duration::from_secs(4);
/// The longest progress step the server keeps, in characters.
pub(crate) const MAX_PROGRESS_STEP_CHARS: usize = 200;
/// The plan error code of work whose location stopped reporting.
pub(crate) const LOCATION_SILENT_CODE: &str = "location_silent";
/// The plan error code of a plan its requester replaced by planning another command on the target.
pub(crate) const PLAN_REPLACED_CODE: &str = "plan_replaced";
/// The plan error code of a plan its requester cancelled, or that no one was waiting for.
pub(crate) const PLAN_CANCELLED_CODE: &str = "plan_cancelled";
/// An unfinished plan no one has read for this long is cancelled; background browser tabs read about once a minute.
pub(crate) const PLAN_UNREAD_SECONDS: i64 = 90;
/// An unfinished plan whose requester left its page this long ago, and has not read it since, is cancelled.
pub(crate) const PLAN_LEFT_SECONDS: i64 = 30;
/// A read records itself on an unfinished plan at most this often, unless the requester had left its page.
pub(crate) const PLAN_READ_RECORD_SECONDS: i64 = 5;
/// Stalled requests failed per write.
pub(crate) const STALLED_WORK_PAGE: i64 = 100;

/// A SQLite WAL reset waits this long for readers while holding the write lock, then retries later.
pub(crate) const CHECKPOINT_READER_WAIT_MS: u64 = 200;
/// How many rule findings a location's health report lists; the count covers the rest.
pub const MAX_REPORTED_RULE_FINDINGS: usize = 50;
/// The longest code, message or path of a reported rule finding, in characters.
pub const MAX_RULE_FINDING_CHARS: usize = 500;
/// The longest commit or image a location reports with a failed load, in characters.
pub(crate) const MAX_REPORTED_DEPLOY_CHARS: usize = 500;
/// The most rows one page of a plan section returns.
pub const PLAN_ROWS_LIMIT: usize = 1000;

/// A platform observation's time is rounded down to this window; a heartbeat is one fact per window.
pub(crate) const OBSERVATION_WINDOW_SECONDS: i64 = 30;
/// The newest `trigger_skipped` events the live problems read; each trigger counts once.
pub(crate) const SKIPPED_TRIGGER_EVENTS: i64 = 200;

/// How long a republish request waits for a location to take it and publish.
pub(crate) const REPUBLISH_EXPIRY_SECONDS: i64 = 900;
/// A republish claim covers a full compile and publication.
pub(crate) const REPUBLISH_LEASE_SECONDS: i64 = 900;
/// The longest a republish request or read holds its response open with `wait`.
pub const MAX_REPUBLISH_WAIT_SECONDS: u64 = 60;
/// How often a waiting request reads the republish's result again.
pub(crate) const REPUBLISH_POLL_MILLISECONDS: u64 = 250;
/// The longest publish error the server keeps.
pub(crate) const MAX_PUBLISH_ERROR_CHARS: usize = 4000;

/// How far back the newest sink delivery reports are read for failing sinks.
pub(crate) const SINK_REPORT_WINDOW_DAYS: i64 = 7;

/// At most this many newest sink delivery reports are read for failing sinks.
pub(crate) const SINK_REPORT_LIMIT: i64 = 1000;

/// What a failing sink's attention names the sink providers whose teardown failed.
pub(crate) const SINK_PROVIDERS: &str = "sink providers";

/// The request a location asks its interpreter for its sinks' delivery totals with.
pub const SINK_DELIVERIES_REQUEST: &str = "sink_deliveries";
/// The runtime request for one pass of copying finished server runs' Recall into the target's store; the reply's `health` is null when the target records no Recall.
pub const RECALL_DELIVERY_REQUEST: &str = "recall_delivery";

/// The longest a location's Recall delivery pass may take to reply: its copy budget, plus listing and the store's own checks. A pass lists the runs it vouches for no earlier than this before its report arrives.
pub const RECALL_DELIVERY_REPLY_SECONDS: u32 = 5 * 60;

/// The kind a location's sink delivery health report is stored under.
pub(crate) const LOCATION_SINK_KIND: &str = "sink_deliveries";
/// The health kind of a location's Recall delivery pass.
pub(crate) const RECALL_DELIVERY_KIND: &str = "recall_delivery";
/// Hours of Recall delivery reports a problem scan reads; a location reports about every five minutes.
pub(crate) const RECALL_REPORT_WINDOW_HOURS: i64 = 24;
/// How long the oldest waiting run may wait for the Recall store before it is a problem.
pub(crate) const RECALL_BACKLOG_GRACE_MINUTES: i64 = 60;

/// A running run-history sync with no progress report for this long has stalled.
pub const SYNC_STALL_SECONDS: i64 = 600;

/// The step unclaimed work reports.
pub(crate) const UNCLAIMED_STEP: &str = "Waiting for the location to take it";

/// The audit action of a location request refused because the location runs another SQLBuild release.
pub(crate) const RELEASE_REFUSED: &str = "location.release_refused";
/// A location retrying with another release has its refusal audited at most once an hour per release it names, unless it checked in between.
pub(crate) const RELEASE_REFUSAL_INTERVAL_SECONDS: i64 = 3600;
/// A refusal is audited at most once in this many seconds per release it names, even while another process of the location checks in.
pub(crate) const RELEASE_REFUSAL_REPEAT_SECONDS: i64 = 60;
/// How long maintenance waits between passes, and so before it retries a step that failed.
pub(crate) const MAINTENANCE_INTERVAL: std::time::Duration = std::time::Duration::from_secs(30);

/// The audit action of a work request refused because the server doesn't know the asking location process for its target.
pub(crate) const WORK_REFUSED: &str = "location.work_refused";
/// A target refused work is audited at most once in this many seconds until it checks in again.
pub(crate) const WORK_REFUSAL_REPEAT_SECONDS: i64 = 30;
/// A target refused work since its last check-in is a problem once the refusals have lasted this long and still go on.
pub(crate) const WORK_REFUSAL_GRACE_SECONDS: i64 = 60;
/// How far back the problem scan reads work refusals; a refusal that lasts is audited again well within it.
pub(crate) const WORK_REFUSAL_WINDOW_SECONDS: i64 = 300;
