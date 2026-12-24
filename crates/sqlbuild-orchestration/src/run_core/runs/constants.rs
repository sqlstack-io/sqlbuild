//! Run limits a host-independent run core shares with its host.

/// `[server] stale_claim_timeout` when unset: how long a lost run blocks the nodes it may still write.
pub(crate) const DEFAULT_STALE_CLAIM_TIMEOUT_SECONDS: i64 = 1_800;

/// The shortest `stale_claim_timeout`, past the worker's longest control grace and the launcher's kill window.
pub(crate) const MIN_STALE_CLAIM_TIMEOUT_SECONDS: i64 = 900;

/// How long after its warehouse deadline a lost run's statements are taken to have stopped.
pub(crate) const WAREHOUSE_DEADLINE_MARGIN_SECONDS: i64 = 300;

/// The event a run's end is recorded as, holding its outcome, reason and reason code.
pub(crate) const RUN_TERMINATED_EVENT: &str = "run_terminated";
/// The server signalled a run's worker to stop.
pub(crate) const WORKER_SIGNALLED_EVENT: &str = "run_worker_signalled";

/// The code a node fails with when its provider is missing secrets.
pub(crate) const MISSING_SECRET_ERROR_CODE: &str = "D012";
/// How a worker's message for such a node starts, and the phrase after its variables.
pub(crate) const MISSING_SECRET_PREFIX: &str = "provider ";
pub(crate) const MISSING_SECRET_PHRASE: &str = " not set (missing from ";

/// The code a node fails with when its worker stopped or vanished while building it; the worker's own execution codes are `R001` to `R012`, `R014` and `R015`.
pub(crate) const WORKER_LOST_ERROR_CODE: &str = "R013";
/// The code a cancelled Python step ends with when its cleanup failed or overran its grace, or its worker was lost while it ran: external work it started may still be running.
pub const EXTERNAL_WORK_ERROR_CODE: &str = "R016";

/// The key a worker's warehouse-user report takes its event ID from, under its claim.
pub const WAREHOUSE_USER_KEY: &str = "warehouse-user";

/// A worker's report of how many statements it sent without its run tag.
pub(crate) const UNTAGGED_STATEMENTS_EVENT: &str = "run_untagged_statements";

/// The key a worker's warehouse-deadline report takes its event ID from, under its claim.
pub const WAREHOUSE_DEADLINE_KEY: &str = "warehouse-deadline";

/// The key that record takes its event ID from, under the lost run's claim, so a run is confirmed once.
pub(crate) const STATEMENTS_CONFIRMED_STOPPED_KEY: &str = "statements-confirmed-stopped";

/// The code a node fails with when a lost run's statements may still write it and the block hasn't reached its age limit.
pub const LOST_RUN_STATEMENTS_ERROR_CODE: &str = "R015";

/// The most group members one scheduler writer turn cancels or skips. The scheduler takes another turn for the rest, so a large group never holds the writer for a turn that grows with its members.
pub(crate) const MEMBER_CHANGES_PER_TURN: usize = 1;
/// Whether group child `r` was retried inside its group: a later attempt of the same member reruns it.
pub(crate) const SUPERSEDED_CHILD: &str = "EXISTS(SELECT 1 FROM {prefix}runs s WHERE s.parent_run_id=r.parent_run_id AND s.rerun_of_run_id=r.run_id)";

/// The node states of a node a run built, as a SQL list.
pub(crate) const BUILT_NODE_STATUSES: &str = "'success','warn'";

/// The group run event recorded when a failed member is queued to run again.
pub(crate) const MEMBER_RETRYING_EVENT: &str = "run_member_retrying";

/// On a run whose failed nodes its automatic retry will build again.
pub(crate) const RETRYING_EVENT: &str = "run_retrying";

/// On a queued automatic retry whose nodes a person's rerun took over.
pub(crate) const RETRY_NARROWED_EVENT: &str = "run_retry_narrowed";

/// The group run event recorded when a retried member succeeds.
pub(crate) const MEMBER_RECOVERED_EVENT: &str = "run_member_recovered";

/// A busy group must not keep a retry request planning indefinitely.
pub(crate) const MEMBER_RETRY_PLANS: usize = 3;

pub(crate) const MEMBER_RETRY_AUDIT_TAG: &[u8] = b"member-retry-request";

/// On a member running when a person retried another, the attempt that retry authorized for what it skips, queued once it ends.
pub(crate) const MEMBER_RESUME_HELD_EVENT: &str = "run_member_resume_held";

/// The lease step a group member retry runs as, which names it in writer-budget logs.
pub(crate) const MEMBER_RETRY_OPERATION: &str = "retry-member";

/// A run-failure event names at most this many failed nodes and reports the full count beside them.
pub(crate) const RUN_FAILURE_NODE_LIMIT: i64 = 20;

/// Finished runs one page of the Recall delivery listing reads, so a page costs the same however many runs a window holds.
pub const RECALL_DELIVERY_RUNS_PER_PAGE: usize = 200;

/// Worker namespaces, or runs' scheduler invocations, one delivery listing statement reads.
pub(crate) const RECALL_DELIVERY_CLAIMS_PER_STATEMENT: usize = 50;

/// The event a group member's build records for the nodes it holds back because of how nodes of upstream members ended, each with its root and chain.
pub(crate) const NODES_HELD_BACK_EVENT: &str = "run_nodes_held_back";

/// The scheduler's decisions about a run's nodes and its worker, which its location copies into the target's Recall store with the worker's events.
pub(crate) const DELIVERED_SCHEDULER_EVENTS: [&str; 4] = [
    NODES_HELD_BACK_EVENT,
    NODE_WAITS_EVENT,
    NODE_WAITS_CLEARED_EVENT,
    "run_worker_lost",
];

/// How a scheduler invocation, which holds the scheduler's events about one run, names it.
pub(crate) const SCHEDULER_INVOCATION_PREFIX: &str = "scheduler/";

use dagnet_server::runs::constants::NODE_WAITS_CLEARED_EVENT;
use dagnet_server::runs::constants::NODE_WAITS_EVENT;

/// Keep a lost worker and its terminal change atomic while leaving room for both changes' projections and notifications.
pub(crate) const RUN_CHANGES_PER_TURN: usize = 2;

/// A rolling Recall delivery listing reads the runs that ended this recently.
pub(crate) const RECALL_DELIVERY_RECENT_HOURS: i64 = 2;
/// It also reads one of this many slices of the run ends a day's listings cover, picked by the time of day, so each run is read once a day.
pub(crate) const RECALL_DELIVERY_SLICES: i32 = 288;
/// Seconds of the day each slice is read for.
pub(crate) const RECALL_DELIVERY_SLICE_SECONDS: u32 = 86_400 / RECALL_DELIVERY_SLICES as u32;
/// And the runs that ended up to this long after the server's run log cutoff, so a run is read before its log goes.
pub(crate) const RECALL_DELIVERY_PRUNE_EDGE_HOURS: i64 = 24;
/// And those that ended up to this long before the cutoff, whose logs retention may not have reached yet.
pub(crate) const RECALL_DELIVERY_PRUNE_LAG_HOURS: i64 = 1;

/// The run node kinds a run listing that selects one node matches.
pub(crate) const LISTED_NODE_KINDS: &str = "'node'";
