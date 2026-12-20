//! Nonterminal node states; terminal states come from NodeOutcome.

pub(crate) const NODE_PENDING: &str = "pending";
pub(crate) const NODE_RUNNING: &str = "running";
pub(crate) const NODE_FAILED: &str = "failed";
/// The node states a rerun from failure, an automatic retry and a group treat as unfinished, as a SQL list.
pub(crate) const UNFINISHED_NODE_STATUSES: &str = "'failed','skipped','cancelled','not_run'";
/// The node states of a node a run built, as a SQL list.
pub(crate) const BUILT_NODE_STATUSES: &str = "'success','warn'";
/// The most node keys one statement lists.
pub(crate) const NODES_PER_STATEMENT: usize = 500;
/// Who requests a run's automatic `[retry]` follow-ups.
pub(crate) const RETRY_ACTOR: &str = "system:retry";
/// A busy group must not keep a retry request planning indefinitely.
pub(crate) const MEMBER_RETRY_PLANS: usize = 3;

/// The most group members one scheduler writer turn cancels or skips. The scheduler takes another turn for the rest, so a large group never holds the writer for a turn that grows with its members.
pub(crate) const MEMBER_CHANGES_PER_TURN: usize = 1;

pub(crate) const HEARTBEAT_TIMEOUT_SECONDS: i64 = 45;
pub(crate) const MONITOR_BATCH_SIZE: usize = 100;
/// The most silent runs one control-store writer turn marks unresponsive; a monitor pass takes further turns up to `MONITOR_BATCH_SIZE`, so a backlog never holds the writer for a turn that grows with it.
pub(crate) const STALE_RUNS_PER_TURN: usize = 10;

pub(crate) const OUTPUT_BATCH_CHUNKS: usize = 256;
pub(crate) const OUTPUT_BATCH_BYTES: usize = 1_048_576;
pub(crate) const RECALL_BATCH_ROWS: usize = 500;
pub(crate) const RECALL_INVOCATION_ID_BYTES: usize = 256;
/// The order a location copies an invocation's rows in: its invocations row last, because a target that holds it holds the rest. Conflicts and metadata are each store's own.
pub(crate) const RECALL_DELIVERY_TABLES: [sqlbuild_recall::schema::models::Table; 8] = [
    sqlbuild_recall::schema::models::Table::Output,
    sqlbuild_recall::schema::models::Table::Events,
    sqlbuild_recall::schema::models::Table::Diagnostics,
    sqlbuild_recall::schema::models::Table::Artifacts,
    sqlbuild_recall::schema::models::Table::ArtifactRefs,
    sqlbuild_recall::schema::models::Table::Heartbeats,
    sqlbuild_recall::schema::models::Table::Delivery,
    sqlbuild_recall::schema::models::Table::Invocations,
];
/// The most rows one delivery page holds.
pub(crate) const RECALL_DELIVERY_PAGE_ROWS: usize = 500;
/// A delivery page stops adding rows once their text and bytes pass this size; it always holds at least one row.
pub(crate) const RECALL_DELIVERY_PAGE_BYTES: usize = 2 * 1024 * 1024;
/// Worker namespaces, or runs' scheduler invocations, one delivery listing statement reads.
pub(crate) const RECALL_DELIVERY_CLAIMS_PER_STATEMENT: usize = 50;

/// Manual requests derive their audit event ID from the run ID so retries find the original.
pub(crate) const MANUAL_JOB_AUDIT_TAG: &[u8] = b"manual-job-request";
pub(crate) const RERUN_AUDIT_TAG: &[u8] = b"rerun-request";
pub(crate) const MEMBER_RETRY_AUDIT_TAG: &[u8] = b"member-retry-request";
/// What to do when a group backfill's window bounds none of the nodes its members build.
pub(crate) const UNUSED_WINDOW_HELP: &str = "select an incremental model, a loader with \
    cursor_column, or a Python asset or check, or leave out the cursor window";

/// Ad-hoc requests derive their audit event ID from the run ID so retries find the original.
pub(crate) const ADHOC_AUDIT_TAG: &[u8] = b"adhoc-run-request";

/// The build setting a full-refresh launch adds to the frozen request and each group child.
pub(crate) const FULL_REFRESH_SETTING: &str = "full_refresh";

/// The reason recorded on a person's plan request; plans carry no reason of their own.
pub(crate) const PLAN_REASON: &str = "plan";

/// A plan only reads warehouse metadata, so it never takes a warehouse a viewer names; `run.warehouse` gates that for runs.
pub(crate) const PLAN_IGNORED_SETTING: &str = "warehouse";

/// Hex digits kept of a worker's invocation-namespaced Recall ID: 128 bits.
pub(crate) const NAMESPACED_ID_HEX: usize = 32;

/// Days a finished run keeps its worker log by default.
pub(crate) const DEFAULT_RUN_LOG_RETENTION_DAYS: u16 = 14;
/// Finished runs per location target that keep their worker logs by default.
pub(crate) const DEFAULT_RUN_LOG_RETENTION_COUNT: u16 = 200;
/// Runs whose logs one writer transaction deletes.
pub(crate) const RUN_LOG_RETENTION_BATCH: usize = 10;
/// Artifact digests checked for remaining references per statement.
pub(crate) const RUN_LOG_DIGEST_CHUNK: usize = 500;
/// The UUID version of the run IDs the server derives from other IDs, which people may not supply.
pub(crate) const DERIVED_RUN_ID_VERSION: usize = 5;

/// A load runs as a build of its managed sources, so the worker's verified build path enforces its write set.
pub(crate) const LOAD_VERB: &str = "load";

/// The ad-hoc setting that carries `--vars`.
pub(crate) const VARS_SETTING: &str = "vars";

/// Whether group child `r` was retried inside its group: a later attempt of the same member reruns it.
pub(crate) const SUPERSEDED_CHILD: &str = "EXISTS(SELECT 1 FROM sqb_runs s WHERE s.parent_run_id=r.parent_run_id AND s.rerun_of_run_id=r.run_id)";
/// The group run event recorded when a failed member is queued to run again.
pub(crate) const MEMBER_RETRYING_EVENT: &str = "run_member_retrying";
/// On a member running when a person retried another, the attempt that retry authorized for what it skips, queued once it ends.
pub(crate) const MEMBER_RESUME_HELD_EVENT: &str = "run_member_resume_held";
/// On a run whose failed nodes its automatic retry will build again.
pub(crate) const RETRYING_EVENT: &str = "run_retrying";
/// On a queued automatic retry whose nodes a person's rerun took over.
pub(crate) const RETRY_NARROWED_EVENT: &str = "run_retry_narrowed";
/// On a run someone asked to cancel, naming who and why.
pub(crate) const CANCEL_REQUESTED_EVENT: &str = "run_cancel_requested";
/// A person forced a cancel already in progress.
pub(crate) const FORCE_CANCEL_REQUESTED_EVENT: &str = "run_force_cancel_requested";
/// A Python step whose cancel callbacks are running, with the grace its worker may take to stop it.
pub(crate) const NODE_STOPPING_EVENT: &str = "run_node_stopping";
/// The scheduler's launch fact, which names the container a worker started in, if any.
pub(crate) const RUN_LAUNCHED_EVENT: &str = "run_launched";
/// The event a run's end is recorded as, holding its outcome, reason and reason code.
pub(crate) const RUN_TERMINATED_EVENT: &str = "run_terminated";
/// The server signalled a run's worker to stop.
pub(crate) const WORKER_SIGNALLED_EVENT: &str = "run_worker_signalled";
/// The scheduler's event for a claimed run; a group member's also lists what it read without waiting for.
pub(crate) const RUN_CLAIMED_EVENT: &str = "run_claimed";
/// A run's report of what its lifecycle event sinks delivered.
pub(crate) const SINK_DELIVERIES_EVENT: &str = "run_sink_deliveries";
/// A worker's report of the warehouse user it connected as.
pub(crate) const WAREHOUSE_USER_EVENT: &str = "run_warehouse_user";
/// The key a worker's warehouse-user report takes its event ID from, under its claim.
pub const WAREHOUSE_USER_KEY: &str = "warehouse-user";
/// A worker's report of how many statements it sent without its run tag.
pub(crate) const UNTAGGED_STATEMENTS_EVENT: &str = "run_untagged_statements";
/// A worker's report of when its warehouse itself stops every statement the run sends.
pub(crate) const WAREHOUSE_DEADLINE_EVENT: &str = "run_warehouse_deadline";
/// The key a worker's warehouse-deadline report takes its event ID from, under its claim.
pub const WAREHOUSE_DEADLINE_KEY: &str = "warehouse-deadline";
/// A run's record that it wrote nodes a lost run blocked, unconfirmed, because the block had reached its age limit.
pub(crate) const LOST_RUN_BLOCK_CLEARED_EVENT: &str = "run_lost_run_block_cleared";
/// The record, on a lost run, that a person confirmed its warehouse statements stopped.
pub(crate) const STATEMENTS_CONFIRMED_STOPPED_EVENT: &str = "run_statements_confirmed_stopped";
/// The key that record takes its event ID from, under the lost run's claim, so a run is confirmed once.
pub(crate) const STATEMENTS_CONFIRMED_STOPPED_KEY: &str = "statements-confirmed-stopped";
/// `[server] stale_claim_timeout` when unset: how long a lost run blocks the nodes it may still write.
pub(crate) const DEFAULT_STALE_CLAIM_TIMEOUT_SECONDS: i64 = 1_800;
/// The shortest `stale_claim_timeout`, past the worker's longest control grace and the launcher's kill window.
pub(crate) const MIN_STALE_CLAIM_TIMEOUT_SECONDS: i64 = 900;
/// How long after its warehouse deadline a lost run's statements are taken to have stopped.
pub(crate) const WAREHOUSE_DEADLINE_MARGIN_SECONDS: i64 = 300;
/// The keys the scheduler ends a run under, after its worker stopped or was stopped without ending it, taking the end's event ID from them under the run's claim.
pub const UNREPORTED_END_KEYS: [&str; 2] = ["local-exit", "local-shutdown"];
/// The group run event recorded when a retried member succeeds.
pub(crate) const MEMBER_RECOVERED_EVENT: &str = "run_member_recovered";
/// The event a claimed run records for the nodes it waits for, each with the run holding it.
pub(crate) const NODE_WAITS_EVENT: &str = "run_node_waits";
/// The key of a group member's `run_claimed` payload listing the upstream members it reads without waiting for.
pub(crate) const NOT_WAITED_FOR_KEY: &str = "not_waited_for";
/// The event a waiting run records when a release hands it nodes, with the run that released them.
pub(crate) const NODE_WAITS_CLEARED_EVENT: &str = "run_node_waits_cleared";
/// The event a group member's build records for the nodes it holds back because of how nodes of upstream members ended, each with its root and chain.
pub(crate) const NODES_HELD_BACK_EVENT: &str = "run_nodes_held_back";
/// The scheduler's decisions about a run's nodes and its worker, which its location copies into the target's Recall store with the worker's events.
pub(crate) const DELIVERED_SCHEDULER_EVENTS: [&str; 4] = [
    NODES_HELD_BACK_EVENT,
    NODE_WAITS_EVENT,
    NODE_WAITS_CLEARED_EVENT,
    "run_worker_lost",
];

/// Prepared publications kept per location and target: the current snapshot and the one before it.
pub(crate) const PUBLICATIONS_PER_TARGET: usize = 2;

/// Selected keys per page of a selection evaluation, and the most a request may ask for.
pub(crate) const SELECTION_PAGE_DEFAULT: u32 = 1_000;
pub(crate) const SELECTION_PAGE_MAX: u32 = 10_000;
/// The key prefix of an audit a selection picks, singular or attached.
pub(crate) const AUDIT_KEY_PREFIX: &str = "audit:";

/// The key prefix of a published loader, which runs as the source it fills rather than as a run node.
pub(crate) const LOADER_KEY_PREFIX: &str = "loader:";

/// A followed run's repeated output reads are audited at most once per person, run and kind in this window, on each server.
pub(crate) const REPEATED_READ_AUDIT: std::time::Duration = std::time::Duration::from_secs(600);

/// The code a node fails with when its worker stopped or vanished while building it; the worker's own execution codes are `R001` to `R012`, `R014` and `R015`.
pub(crate) const WORKER_LOST_ERROR_CODE: &str = "R013";
/// The code a cancelled Python step ends with when its cleanup failed or overran its grace, or its worker was lost while it ran: external work it started may still be running.
pub const EXTERNAL_WORK_ERROR_CODE: &str = "R016";
/// The code a node fails with when a lost run's statements may still write it and the block hasn't reached its age limit.
pub const LOST_RUN_STATEMENTS_ERROR_CODE: &str = "R015";

/// The code a node fails with when its provider is missing secrets.
pub(crate) const MISSING_SECRET_ERROR_CODE: &str = "D012";
/// How a worker's message for such a node starts, and the phrase after its variables.
pub(crate) const MISSING_SECRET_PREFIX: &str = "provider ";
pub(crate) const MISSING_SECRET_PHRASE: &str = " not set (missing from ";
/// The fewest characters of a run ID `run:`, `failed:` and `skipped:` take, like a short git hash.
pub(crate) const MIN_RUN_ID_PREFIX: usize = 8;
/// How many runs an ambiguous run ID prefix lists.
pub(crate) const MAX_LISTED_RUN_MATCHES: usize = 5;
/// The most failed audits `failed:` reads from one run.
pub(crate) const PAST_RUN_AUDIT_LIMIT: usize = 10_000;
/// Run node statuses `failed:` selects: what failed, was cancelled or was never reached.
pub(crate) const FAILED_RUN_NODE_STATUSES: [&str; 3] = ["failed", "cancelled", "not_run"];
/// The run node status `skipped:` selects.
pub(crate) const SKIPPED_RUN_NODE_STATUS: &str = "skipped";
/// An audit check that was not run because the target lacks a read: neither run nor failed, so run selectors leave it out.
pub(crate) const NOT_RUN_STATUS: &str = "not_run";
/// The kind of a run node row that records an attached check.
pub(crate) const CHECK_KIND: &str = "check";
/// The most changes a worker sends in one batch; the server refuses a larger one.
pub(crate) const MAX_RUN_CHANGE_BATCH: usize = 500;
/// Keep a lost worker and its terminal change atomic while leaving room for both changes' projections and notifications.
pub(crate) const RUN_CHANGES_PER_TURN: usize = 2;
/// Runs one statement looks up by ID: a full page of runs, well inside every store's bound-parameter limit.
pub(crate) const RUNS_PER_STATEMENT: usize = 1_000;

/// The code refusing an ad-hoc build of one job group, which runs only as the group.
pub(crate) const ADHOC_GROUP_CODE: &str = "S028";

/// How an ad hoc group of the jobs a build names starts its description, before the jobs.
pub(crate) const ADHOC_GROUP_LABEL: &str = "ad hoc";

/// A clone check's note: it lists what the published version selects, not what the origin holds.
pub(crate) const CLONE_CHECK_NOTE: &str =
    "Planned from the published version; relations missing from the origin show when it runs.";
/// The cursor settings a frozen run's window replaces.
pub const WINDOW_CURSOR_SETTINGS: [&str; 6] = [
    "start_cursor",
    "end_cursor",
    "start_cursor_ts",
    "end_cursor_ts",
    "start_cursor_int",
    "end_cursor_int",
];

/// The kinds of event queuing a run appends, in order; the last one's storage cursor is the run's.
pub(crate) const QUEUED_EVENT_KINDS: [&str; 2] = ["run_requested", "run_queued"];
/// The lease step a group member retry runs as, which names it in writer-budget logs.
pub(crate) const MEMBER_RETRY_OPERATION: &str = "retry-member";
