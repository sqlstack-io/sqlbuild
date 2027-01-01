use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sqlbuild_recall::records::models::{RecallRow, RecallValue, RowEnvelope};
use sqlbuild_recall::store::errors::StoreError;
use sqlbuild_recall::store::models::InsertOutcome;
use sqlbuild_recall::store::types::{RecallStore, RecallStoreOpener};

use crate::control_store::tests::store_test_types::Backend;
use crate::runs::models::RunChange;
use crate::warehouse_metadata::models::{
    MetadataBatch, WarehouseHistoryKind, WarehouseSyncResponse,
};
use chrono::{DateTime, Utc};
use dagnet_server::groups::models::RunStatus;
use dagnet_server::runs::models::{NodeOutcome, RunOutcome};
use dagnet_server::runs::types::EndedRange;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use futures_util::future::BoxFuture;
use uuid::Uuid;

pub(crate) struct ApiContractTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_status: RunStatus,
}

/// Every pair of node facts, each finished through the worker API on one store backend.
pub(crate) struct NodeFactsFinishTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The scope of a person's retry the worker finishes in place of the member's first attempt.
    pub(crate) retry: Option<dagnet_server::runs::models::RetryMemberScope>,
    /// Pairs of node facts the server takes as the worker derives them: all of them.
    pub(crate) expected_pairs: usize,
}

pub(crate) struct PublishEncodingTestCase {
    pub(crate) description: &'static str,
    pub(crate) forged_bearer: Option<&'static str>,
    pub(crate) encoding: &'static str,
    pub(crate) body: fn() -> Vec<u8>,
    pub(crate) expected_status: reqwest::StatusCode,
}

pub(crate) struct OlderServerTestCase {
    pub(crate) description: &'static str,
    pub(crate) refusal: reqwest::StatusCode,
    pub(crate) expected_requests: usize,
}

pub(crate) struct DevelopmentTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_status: dagnet_server::scheduler::models::TriggerStatus,
    /// The names of the first target's location and of a second target's location.
    pub(crate) expected_names: [&'static str; 2],
}

pub(crate) struct OlderServerReportTestCase {
    pub(crate) description: &'static str,
    pub(crate) error_message: Option<&'static str>,
    pub(crate) expected_upgrade_refusal: bool,
}

pub(crate) struct WorkerRedirectTestCase {
    pub(crate) description: &'static str,
    pub(crate) expected_status: reqwest::StatusCode,
}

pub(crate) struct WorkerDeadlineTestCase {
    pub(crate) description: &'static str,
    pub(crate) budget: std::time::Duration,
    pub(crate) expected_kind: sqlbuild_recall::store::errors::StoreErrorKind,
    pub(crate) expected_arrival: bool,
}

pub(crate) struct RecallListingWindowsTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) run_log_days: Option<u16>,
    pub(crate) expected_listed: &'static [&'static str],
}

pub(crate) struct RecallSliceCoverageTestCase {
    pub(crate) description: &'static str,
    pub(crate) retention_days: i64,
    pub(crate) pass_offset_seconds: i64,
    pub(crate) pass_interval_seconds: i64,
    pub(crate) run_step_seconds: usize,
    pub(crate) expected_unread: &'static [&'static str],
}

pub(crate) struct RecallWindowBoundsTestCase {
    pub(crate) description: &'static str,
    pub(crate) listed_at: chrono::DateTime<chrono::Utc>,
    pub(crate) since: chrono::DateTime<chrono::Utc>,
    pub(crate) expected_ranges: Vec<EndedRange>,
}

pub(crate) struct RecallListingPagesTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) runs: usize,
    pub(crate) expected_pages: usize,
}

pub(crate) struct RecallListingWorkTestCase {
    pub(crate) description: &'static str,
    pub(crate) rows_per_invocation: usize,
    pub(crate) expected_listed: usize,
    /// The most SQLite VM steps the whole listing may take.
    pub(crate) expected_steps_at_most: u64,
}

pub(crate) struct RecallDeliveryTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// A lifecycle event's `row_count` and `error_code`, which the server keeps only in columns.
    pub(crate) expected_payload_fields: (i64, &'static str),
    /// The execution event's `duration_ms` and `row_count` as the target reads them.
    pub(crate) expected_promoted: (f64, i64),
}

/// A run whose worker stored `worker_events` of one invocation, each a type and how many, reported `worker_reports`, then the scheduler recorded `scheduler_changes` for its claim and the worker finished with each of `worker_finishes`; the run is then stored with each of `stored_statuses`. And that invocation as the target reads it once copied twice.
pub(crate) struct ReportedEndingTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) worker_events: &'static [(&'static str, usize)],
    /// Events of the worker's that reach the server only after the first copy, each a type, how many and their payload; a second copy takes them, as a copy that has not settled does.
    pub(crate) late_events: &'static [(&'static str, usize, &'static str)],
    pub(crate) worker_reports: fn() -> Vec<RunChange>,
    pub(crate) scheduler_changes: fn(Uuid) -> Vec<RunChange>,
    pub(crate) worker_finishes: &'static [(NodeOutcome, RunOutcome)],
    pub(crate) stored_statuses: &'static [&'static str],
    /// The invocation's ending events in the target, each with its producer.
    pub(crate) expected_endings: Vec<(&'static str, &'static str)>,
    pub(crate) expected_status: &'static str,
    /// Whether the invocation's duration is `none`, measured `from start`, or `from claim`.
    pub(crate) expected_duration: &'static str,
}

/// A run in the first location waits for a node a run in location `holder_location` holds, and that location's copy of the waiting run's Recall.
pub(crate) struct SchedulerDecisionDeliveryTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) holder_location: usize,
    /// The holder each copied decision names: the holder's run ID, or null across locations.
    pub(crate) expected_holder: RecallValue,
}

pub(crate) struct ApiReadTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_runs: usize,
    pub(crate) expected_ticks: usize,
}

/// What a newer server sets in a worker's execution: the path, then the JSON it sets there.
pub(crate) type NewerEdit = Option<(&'static [&'static str], &'static str)>;

/// A newer server that edits a worker's execution, and whether the worker then starts.
pub(crate) struct NewerServerTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// What the server sets; `None` serves the execution as it is.
    pub(crate) edit: NewerEdit,
    /// The run's status once the worker tried to start, and the part its refusal names.
    pub(crate) expected_status: RunStatus,
    pub(crate) expected_unreadable: Option<&'static str>,
    /// Whether the server answers the worker's coded failure report busy until its last attempt, then refuses the reason code with a reason, as an older release does.
    pub(crate) busy_then_older: bool,
}

/// Where the real API is and what a newer server sets in a worker's execution.
#[derive(Clone)]
pub(crate) struct NewerServer {
    pub(crate) real: String,
    pub(crate) edit: NewerEdit,
}

pub(crate) struct TestApi {
    pub(crate) url: String,
    pub(crate) shutdown: tokio::sync::oneshot::Sender<()>,
    pub(crate) task: tokio::task::JoinHandle<Result<(), ControlError>>,
}

pub(crate) struct SseConnection {
    pub(crate) response: reqwest::Response,
    pub(crate) pending: Vec<u8>,
}

pub(crate) struct ResetProxy {
    pub(crate) store: dagnet_store::store::models::ControlStore,
    pub(crate) reset: tokio::sync::watch::Sender<u64>,
    pub(crate) shutdown: tokio::sync::oneshot::Sender<()>,
    pub(crate) task: tokio::task::JoinHandle<()>,
}

pub(crate) struct PersonLiveTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_denied_feed: reqwest::StatusCode,
    pub(crate) expected_disabled_bootstrap: reqwest::StatusCode,
}

pub(crate) struct ChangesTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_generation: i64,
}

pub(crate) struct LocationHealthTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_observations: usize,
}

pub(crate) struct RepublishTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) publishes: bool,
    pub(crate) outcome: fn(uuid::Uuid) -> crate::platform::models::LocationWorkOutcome,
    pub(crate) expected_state: dagnet_server::platform::models::RepublishState,
    pub(crate) expected_error: Option<&'static str>,
}

pub(crate) struct RepublishBurstTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Requests, each with its own ID, while none is claimed, then while one runs.
    pub(crate) bursts: (usize, usize),
    /// Work queued for the target after the first burst, IDs reading back the joined republish under their own ID and reason, requests audited as joining, whether a resent joined ID queues nothing and whether resending it for another target is refused, work queued for another target, and work queued for the target after the second burst.
    pub(crate) expected_counts: (i64, usize, i64, (bool, bool), i64, i64),
}

pub(crate) struct AnonymousRepublishTestCase {
    pub(crate) description: &'static str,
    /// `[server] allow_anonymous_republish`.
    pub(crate) allowed: bool,
    /// `[server.anonymous_republish_locations]` entries, for the requested location (`0`) or another one (`1`).
    pub(crate) overrides: &'static [(usize, bool)],
    /// The HTTP statuses of a republish request, its status read and the discovered sets read, all without credentials, and who the request was recorded as.
    pub(crate) expected_responses: (u16, u16, u16, Option<&'static str>),
}

pub(crate) struct AnonymousRunReadsTestCase {
    pub(crate) description: &'static str,
    /// `[server.anonymous_run_reads]`.
    pub(crate) settings: dagnet_server::api::models::AnonymousRunReads,
    /// The headers the reader sends, given an administrator's session.
    pub(crate) credentials:
        fn(&dagnet_auth::credentials::models::IssuedSession) -> Vec<(&'static str, String)>,
    /// The statuses of the run list, the run's family, its output lines and a node's error, whether the list holds the run, and the output lines read.
    pub(crate) expected_reads: ((u16, u16, u16, u16), bool, &'static [&'static str]),
}

pub(crate) struct AnonymousRunReadsCredentialsTestCase {
    pub(crate) description: &'static str,
    /// A header the request carries instead of no credentials.
    pub(crate) header: (&'static str, &'static str),
    /// The statuses of the run list without credentials and with `header`.
    pub(crate) expected_statuses: (u16, u16),
}

pub(crate) struct AnonymousRepublishCredentialsTestCase {
    pub(crate) description: &'static str,
    /// A header the request carries instead of no credentials.
    pub(crate) header: (&'static str, &'static str),
    /// The statuses of the same republish request without credentials and with `header`.
    pub(crate) expected_statuses: (u16, u16),
}

pub(crate) struct AnonymousAddressTestCase {
    pub(crate) description: &'static str,
    /// The `Host` and `Origin` headers a request without credentials carries; an empty one is left out.
    pub(crate) host_and_origin: (&'static str, &'static str),
    /// The statuses of the republish request, its status read and the discovered sets read, who the request was recorded as, and the republish answer's `Cache-Control`.
    pub(crate) expected_responses: (u16, u16, u16, Option<&'static str>, Option<&'static str>),
}

pub(crate) struct AnonymousProxyTestCase {
    pub(crate) description: &'static str,
    /// The proxy's username header, when the request carries one.
    pub(crate) username: Option<&'static str>,
    /// The republish request's status, and who it was recorded as.
    pub(crate) expected_republish: (u16, Option<&'static str>),
}

pub(crate) struct AnonymousRouteTestCase {
    pub(crate) description: &'static str,
    /// The documented routes, by method and path, that answer a request without credentials differently once anonymous republish is on.
    pub(crate) expected_opened: &'static [(&'static str, &'static str)],
}

pub(crate) struct WorkRefusalTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Recorded refusals and whether the target is a problem after retries within the grace.
    pub(crate) expected_within_grace: (usize, bool),
    /// The same once refusals started past the grace and still go on.
    pub(crate) expected_past_grace: (usize, bool),
    /// Whether the next poll claims nothing, recorded refusals, and the problem after the check-in.
    pub(crate) expected_after_check_in: (Option<bool>, usize, bool),
}

pub(crate) struct LocationWorkTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_generation: i64,
}

pub(crate) struct ColumnLineageTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_orders_edges: Vec<(&'static str, &'static str)>,
    pub(crate) expected_leaf_edges: usize,
}

pub(crate) struct StateTableClassificationTestCase {
    pub(crate) description: &'static str,
    pub(crate) expected_tables: Vec<&'static str>,
    pub(crate) expected_last_kinds: [WarehouseHistoryKind; 2],
}

pub(crate) struct StatementCountTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Each read's most store statements.
    pub(crate) expected_budgets: [(&'static str, usize); 13],
}

pub(crate) struct WarehouseMetadataTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_observations: usize,
}

/// Coverage of models whose full refresh or full replay failed, was promoted, or was promoted without its history publish.
pub(crate) struct MicrobatchRebuildCoverageTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Per model, the generation coverage reads and the gaps it reports.
    pub(crate) expected_outcome: [(&'static str, &'static str, bool); 6],
}

pub(crate) struct CheckListRerunTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_before: (&'static str, &'static str),
    pub(crate) expected_after: (&'static str, &'static str),
    pub(crate) expected_revalidated: u16,
}

pub(crate) struct CheckListRebuildTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_listed: (&'static str, &'static str),
    pub(crate) expected_revalidated: u16,
    /// The held tag's status once a late older result arrives.
    pub(crate) expected_late: u16,
}

pub(crate) struct MirrorConflictTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) kind: WarehouseHistoryKind,
    pub(crate) fixture: &'static str,
    /// The record's source id, time and value fields.
    pub(crate) fields: [&'static str; 3],
    pub(crate) ingest: MirrorIngest,
    /// Two rows of one source id as (time, value), each delivered in its own page.
    pub(crate) rows: [(&'static str, &'static str); 2],
    pub(crate) expected_row: (&'static str, &'static str),
    /// The kept value in its typed mirror column, for kinds that have one.
    pub(crate) expected_column: Option<&'static str>,
}

/// A kept mirror row as (source id, record time, record value, column time, typed column value).
pub(crate) type KeptMirrorRow = (String, DateTime<Utc>, String, DateTime<Utc>, Option<String>);

/// Mirrors one page of a history kind.
pub(crate) type MirrorIngest =
    for<'a> fn(
        &'a ControlStore,
        (Uuid, &'a str),
        &'a MetadataBatch,
    ) -> BoxFuture<'a, Result<WarehouseSyncResponse, ControlError>>;

pub(crate) struct PasswordApiTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_lifetime: i64,
}

pub(crate) struct ProxyApiTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) trusted_peer: &'static str,
    pub(crate) expected_sessions: i64,
}

pub(crate) struct ProxyProvisioningTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Untrusted peer, missing username, another host, a taken name, and a newcomer under `reject`.
    pub(crate) expected_refusals: [reqwest::StatusCode; 5],
    /// A read under another host name the proxy serves.
    pub(crate) expected_other_host_read: reqwest::StatusCode,
    /// Cross-site post, HTTPS twin, no proof, the origin, then the CSRF header under another host.
    pub(crate) expected_write_statuses: [reqwest::StatusCode; 6],
    /// The newcomer's role assignments as JSON rows.
    pub(crate) expected_roles: &'static str,
    /// The change feed's cache-control, buffering and content-type headers.
    pub(crate) expected_feed_headers: [&'static str; 3],
}

/// One identity-header request from one socket peer to a server signing people in one way.
pub(crate) struct ProxyPeerTrustTestCase {
    pub(crate) description: &'static str,
    pub(crate) login: dagnet_server::api::models::HumanLogin,
    pub(crate) peer: &'static str,
    pub(crate) forwarding_headers: &'static [(&'static str, &'static str)],
    pub(crate) username: &'static str,
    pub(crate) expected_status: reqwest::StatusCode,
    pub(crate) expected_provisioned: bool,
}

/// One request from a trusted proxy peer, naming a person, under one `Host` and set of headers.
pub(crate) struct ProxyHostTestCase {
    pub(crate) description: &'static str,
    pub(crate) allowed_hosts: &'static [&'static str],
    pub(crate) peer: &'static str,
    pub(crate) request: (&'static str, &'static str),
    pub(crate) headers: &'static [(&'static str, &'static str)],
    pub(crate) username: &'static str,
    pub(crate) expected_status: reqwest::StatusCode,
    pub(crate) expected_provisioned: bool,
}

pub(crate) struct ProxyPeersDefaultTestCase {
    pub(crate) description: &'static str,
    pub(crate) configuration: serde_json::Value,
    pub(crate) expected_peers: &'static [&'static str],
}

pub(crate) struct ExternalSessionTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_viewer_statuses: [u16; 3],
}

pub(crate) struct OidcApiTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_authentications: usize,
}

pub(crate) struct OidcGroupsTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_granting_role: &'static str,
    pub(crate) expected_rejected_mappings: usize,
}

pub(crate) struct OidcThrottleTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_allowed: usize,
}

pub(crate) struct CliLoginTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_exchanges: usize,
}

/// A refused request's URL and, for writes, its JSON body.
pub(crate) type DenialRequest = (String, Option<serde_json::Value>);

pub(crate) struct DenialTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_status: u16,
}

pub(crate) struct RunIdRefusalTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_refusal_status: u16,
    pub(crate) expected_random_status: u16,
}

pub(crate) struct CustomRoleApiTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_statuses: [u16; 2],
}

pub(crate) struct UiAssetTestCase {
    pub(crate) description: &'static str,
    pub(crate) method: reqwest::Method,
    pub(crate) path: &'static str,
    pub(crate) expected_status: u16,
    pub(crate) expected_body: &'static str,
    pub(crate) expected_cache: Option<&'static str>,
    /// Whether the response carries the UI's content security policy.
    pub(crate) expected_policy: bool,
}

pub(crate) struct UiPathTestCase {
    pub(crate) description: &'static str,
    pub(crate) path: &'static str,
    pub(crate) expected_status: u16,
    pub(crate) expected_body: &'static str,
}

pub(crate) struct CompressionTestCase {
    pub(crate) description: &'static str,
    pub(crate) method: reqwest::Method,
    /// `{location}` stands for the fixture's location ID.
    pub(crate) path: &'static str,
    pub(crate) accept_encoding: &'static str,
    pub(crate) expected_status: u16,
    pub(crate) expected_gzip: bool,
}

pub(crate) struct ServerErrorTestCase {
    pub(crate) description: &'static str,
    pub(crate) path: &'static str,
    pub(crate) expected_status: u16,
    pub(crate) expected_body: &'static str,
}

/// The node report shape a server had before failed nodes carried error text.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(dead_code)]
pub(crate) struct OlderNodeReport {
    event_id: uuid::Uuid,
    run_id: uuid::Uuid,
    claim_id: Option<uuid::Uuid>,
    change: OlderNodeFinished,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(dead_code)]
pub(crate) struct OlderNodeFinished {
    kind: String,
    node_key: String,
    outcome: dagnet_server::runs::models::NodeOutcome,
    rows_affected: Option<i64>,
    error_code: Option<String>,
    skipped_because_of: Option<String>,
}

/// The run report shape a server had before run nodes recorded rows, progress and `not_run`.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(dead_code)]
pub(crate) struct PreviousRunReport {
    event_id: uuid::Uuid,
    run_id: uuid::Uuid,
    claim_id: Option<uuid::Uuid>,
    change: PreviousRunChange,
}

#[derive(serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[allow(dead_code)]
pub(crate) enum PreviousRunChange {
    NodeStarted {
        node_key: String,
    },
    NodeFinished {
        node_key: String,
        outcome: PreviousNodeOutcome,
        rows_affected: Option<i64>,
        error_code: Option<String>,
        skipped_because_of: Option<String>,
        error_message: Option<String>,
    },
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[allow(dead_code)]
pub(crate) enum PreviousNodeOutcome {
    Success,
    Warn,
    Failed,
    Skipped,
    Cancelled,
}

pub(crate) struct PreviousServerTestCase {
    pub(crate) description: &'static str,
    pub(crate) change: crate::runs::models::RunChange,
    pub(crate) expected_upgrade_refusal: bool,
}

pub(crate) struct PlanTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Whether the person asks to plan again rather than reuse a kept plan.
    pub(crate) fresh: bool,
    /// When the plan the location answered with was made, for a reused plan.
    pub(crate) reused_from: Option<&'static str>,
    pub(crate) expected_selection: &'static [&'static str],
    pub(crate) expected_warning: &'static str,
}

pub(crate) struct PlanTimingsReadTestCase {
    pub(crate) description: &'static str,
    pub(crate) timings: serde_json::Value,
    /// Whether the plan's summary reads.
    pub(crate) expected_read: bool,
}

pub(crate) struct DeclarationSourcesTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_job: serde_json::Value,
    pub(crate) expected_trigger: serde_json::Value,
}

pub(crate) struct UpcomingTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_hourly: [&'static str; 5],
    pub(crate) expected_calendar: [&'static str; 3],
}

pub(crate) struct AcknowledgementTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Statuses of: acknowledge, the same request retried, a run of another target, withdraw.
    pub(crate) expected_statuses: [u16; 4],
    /// Whether acknowledging, retrying and withdrawing each changed anything.
    pub(crate) expected_applied: [bool; 3],
    pub(crate) expected_acknowledged_by: &'static str,
}

pub(crate) struct AttentionAcknowledgementTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Statuses of: acknowledge, retry, reused event ID, same shape again, empty key, array shape, large shape.
    pub(crate) expected_statuses: [u16; 7],
    /// Whether each of acknowledge, retry, same shape, worse shape, other key, withdraw, again applied.
    pub(crate) expected_applied: [bool; 7],
    pub(crate) expected_acknowledged_by: &'static str,
    pub(crate) expected_snooze_hours: i64,
    /// Listed keys after the worse shape and another condition, then after withdrawing the first.
    pub(crate) expected_keys: (&'static [&'static str], &'static [&'static str]),
}

pub(crate) struct AttentionSnoozeTestCase {
    pub(crate) description: &'static str,
    pub(crate) snooze: dagnet_server::acknowledgements::models::AttentionSnooze,
    pub(crate) expected_snooze_seconds: serde_json::Value,
    pub(crate) expected_until_seconds: Option<i64>,
    pub(crate) expected_same_shape_applies_after_a_wait: bool,
}

pub(crate) struct SnoozeParseTestCase {
    pub(crate) description: &'static str,
    pub(crate) text: &'static str,
    /// The snooze in seconds (none for no time limit), or part of the error message.
    pub(crate) expected_seconds: Result<Option<i64>, &'static str>,
}

pub(crate) struct AutomaticWithdrawalTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Whether the first and the second viewer's identical withdrawal applied.
    pub(crate) expected_applied: [bool; 2],
    pub(crate) expected_reason: &'static str,
    pub(crate) expected_withdrawals: usize,
}

pub(crate) struct NamedWithdrawalTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Statuses of: acknowledge, re-acknowledge, stale withdrawal, acknowledge naming one, current withdrawal.
    pub(crate) expected_statuses: [u16; 5],
    /// Whether the withdrawal naming the first and then the second acknowledgement applied.
    pub(crate) expected_applied: [bool; 2],
    pub(crate) expected_standing_after_stale: &'static str,
}

pub(crate) struct ListingPlanTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// How the backend shows a plan.
    pub(crate) explain: &'static str,
    pub(crate) expected_index: &'static str,
    /// Plan lines that would mean the whole audit log is read.
    pub(crate) expected_full_scans: &'static [&'static str],
}

pub(crate) struct SelectionVariablesTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// What someone with view.sql reads: Python readers, then each variable.
    pub(crate) expected_read_back: serde_json::Value,
    /// What someone without view.sql reads: name, allowed, default, target value and jobs.
    pub(crate) expected_withheld: serde_json::Value,
}

pub(crate) struct ProvidersTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_jobs: Vec<&'static str>,
}

pub(crate) struct NodeStatesTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_listed: usize,
}

pub(crate) struct ChangedBuildTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_before_plan: serde_json::Value,
}

/// A changed build written before its never-built, load and Python lists, read by this version.
pub(crate) struct OlderChangedBuildTestCase {
    pub(crate) description: &'static str,
    pub(crate) written: fn() -> serde_json::Value,
    /// Reads the five lists in order: never built, loads, Python assets, changed, downstream.
    pub(crate) read: fn(serde_json::Value) -> [Vec<String>; 5],
    pub(crate) expected_lists: [&'static [&'static str]; 5],
}

pub(crate) struct JobConcurrencyCapHealthTestCase {
    pub(crate) description: &'static str,
    pub(crate) caps: &'static [(&'static str, u32)],
    /// Each warning as `(job_key, job_concurrency_limit, amount, cap, message)`; empty when no job_concurrency_limit_capped observation is expected.
    pub(crate) expected_warnings: &'static [(&'static str, &'static str, u32, u32, &'static str)],
}

/// Pruning many builds on one backend: one ranking for the whole pass, and bounded writer turns.
pub(crate) struct StateHistoryPruneTurnsTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) builds: i64,
    pub(crate) expected_writer_turns: usize,
}

pub(crate) struct StateHistoryRetentionTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) configured: Option<u16>,
    pub(crate) expected_versions: u16,
}

/// One node with 100 builds past a limit of one, beside `kept_nodes.0` and then `kept_nodes.1` other nodes with one build each, on SQLite: the costliest pruning writer turn of the larger store takes at most `expected_most_growth_percent` percent of the smaller's VM steps.
pub(crate) struct StateHistoryCostTestCase {
    pub(crate) description: &'static str,
    pub(crate) kept_nodes: (usize, usize),
    pub(crate) expected_most_growth_percent: u64,
}

/// Builds of one node and results of one check, each stored both in a state namespace with no database and in one with a database, pruned to `versions`: every namespace keeps `expected_kept` rows, named `database node` or `database check` with `(none)` for no database, in name order.
pub(crate) struct StateHistoryNamespaceTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) versions: u16,
    pub(crate) expected_kept: &'static [(&'static str, usize)],
}

/// A SQLite store in one auto-vacuum mode whose pruning frees most of its pages.
pub(crate) struct SqliteReclaimTestCase {
    pub(crate) description: &'static str,
    pub(crate) auto_vacuum: &'static str,
    pub(crate) expected_mode: i64,
}

pub(crate) struct JobPlanTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The job's `work`, as a published job definition holds it.
    pub(crate) work: &'static str,
    /// The nodes the published job selects, as JSON: a clone copies them, a janitor selects none.
    pub(crate) selection: &'static str,
    pub(crate) expected_command: crate::runs::models::RunCommand,
    /// The command's flags the plan and the launch both freeze, as JSON.
    pub(crate) expected_settings: &'static str,
}

pub(crate) struct GroupPlanTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Each member's job, stage and frozen nodes, in the group's order.
    pub(crate) expected_members: &'static [(&'static str, u32, &'static [&'static str])],
    /// The failed member's error as the summary shows it, its warehouse secret redacted.
    pub(crate) expected_member_error: &'static str,
}

pub(crate) struct PlanDiffTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The diff of a model the document left out, as it reads back.
    pub(crate) expected_detached_diff: &'static [&'static str],
}

pub(crate) struct IngestionTurnTestCase {
    pub(crate) description: &'static str,
    pub(crate) pages: usize,
    pub(crate) relations_per_page: usize,
    pub(crate) expected_writer_first: bool,
}

/// One request to add a person who signs in with a password, and what it leaves behind.
pub(crate) struct PasswordPersonTestCase {
    pub(crate) description: &'static str,
    /// Whose session asks, signed in with the shared password; none asks signed out.
    pub(crate) signed_in_as: &'static [&'static str],
    pub(crate) body: serde_json::Value,
    pub(crate) expected_status: reqwest::StatusCode,
    /// Whether the new person can then sign in with the password given.
    pub(crate) expected_sign_in: bool,
    /// The built-in roles the new person holds everywhere afterwards.
    pub(crate) expected_roles: &'static [&'static str],
}

/// A way people sign in other than passwords, built for the development person.
pub(crate) struct NoPasswordPeopleTestCase {
    pub(crate) description: &'static str,
    pub(crate) login: fn(uuid::Uuid) -> dagnet_server::api::models::HumanLogin,
    pub(crate) expected_status: reqwest::StatusCode,
}

pub(crate) struct ServiceAccountLifecycleTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// `sqbk_` and the random characters after it.
    pub(crate) expected_key_length: usize,
    /// Keys that work while a rotation's overlap lasts: the new one and the replaced one.
    pub(crate) expected_overlap_keys: usize,
}

pub(crate) struct ServiceAccountPermissionTestCase {
    pub(crate) description: &'static str,
    /// The built-in role of the person who asks.
    pub(crate) role: dagnet_auth::access::models::BuiltinRole,
    pub(crate) expected_list: reqwest::StatusCode,
    pub(crate) expected_create: reqwest::StatusCode,
}

pub(crate) struct ImportedKeyTestCase {
    pub(crate) description: &'static str,
    pub(crate) key: &'static str,
    /// Part of the refusal.
    pub(crate) expected_error: &'static str,
}

pub(crate) struct ImportedKeyAcceptedTestCase {
    pub(crate) description: &'static str,
    pub(crate) key: &'static str,
    pub(crate) expected_origin: &'static str,
    pub(crate) expected_status: reqwest::StatusCode,
}

pub(crate) struct PersonImportTestCase {
    pub(crate) description: &'static str,
    pub(crate) expected_error: &'static str,
}

/// Adds a request's credentials, or none.
pub(crate) type Authorize = fn(reqwest::RequestBuilder, &str) -> reqwest::RequestBuilder;

pub(crate) struct ProxyKeyTestCase {
    pub(crate) description: &'static str,
    /// The proxy's only trusted peer; the test client is `127.0.0.1`.
    pub(crate) trusted_peer: &'static str,
    pub(crate) authorize: Authorize,
    pub(crate) expected_status: reqwest::StatusCode,
    /// Whom the request authenticated as; empty when it was refused.
    pub(crate) expected_name: &'static str,
}

pub(crate) struct ProxyBindingTestCase {
    pub(crate) description: &'static str,
    pub(crate) expected_status: reqwest::StatusCode,
}

pub(crate) struct KeyOnlyTestCase {
    pub(crate) description: &'static str,
    pub(crate) authorize: Authorize,
    pub(crate) expected_status: reqwest::StatusCode,
    pub(crate) expected_cache_control: &'static str,
}

pub(crate) struct KeyedRoleTestCase {
    pub(crate) description: &'static str,
    /// The role of the service account whose key makes the change.
    pub(crate) role: dagnet_auth::access::models::BuiltinRole,
    /// The route, with `{target}`, `{key}`, `{person}` and `{sole_admin}` filled in.
    pub(crate) path: &'static str,
    pub(crate) body: &'static str,
    pub(crate) expected_status: reqwest::StatusCode,
    pub(crate) expected_denials: usize,
}

pub(crate) struct ServiceAccountRoleTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) from: dagnet_auth::access::models::BuiltinRole,
    pub(crate) to: &'static str,
    pub(crate) expected_roles: &'static [&'static str],
}

pub(crate) struct LoginModeTestCase {
    pub(crate) description: &'static str,
    pub(crate) login: fn() -> dagnet_server::api::models::HumanLogin,
    pub(crate) expected_status: reqwest::StatusCode,
    pub(crate) expected_mode: &'static str,
}

/// One request to a development listener, with `{port}` standing for the listener's port.
pub(crate) struct DevelopmentHostTestCase {
    pub(crate) description: &'static str,
    pub(crate) bind: &'static str,
    pub(crate) allowed: &'static [&'static str],
    pub(crate) host: &'static str,
    pub(crate) origin: Option<&'static str>,
    pub(crate) expected_status: reqwest::StatusCode,
}

/// A development listener beyond loopback without the opt-in.
pub(crate) struct DevelopmentListenerTestCase {
    pub(crate) description: &'static str,
    pub(crate) bind: &'static str,
    pub(crate) expected_refusal: &'static str,
}

pub(crate) fn republish_published(
    snapshot_id: uuid::Uuid,
) -> crate::platform::models::LocationWorkOutcome {
    crate::platform::models::LocationWorkOutcome::Published {
        snapshot_id,
        generation: 2,
    }
}

pub(crate) fn republish_failed(_: uuid::Uuid) -> crate::platform::models::LocationWorkOutcome {
    crate::platform::models::LocationWorkOutcome::PublishFailed {
        generation: 2,
        error: "orders does not parse".into(),
    }
}

/// A selection cost read per store: every fact `(job, node, folder, credits, previous)` and the series batch totals.
pub(crate) struct CostSelectionTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_all: Vec<(
        serde_json::Value,
        serde_json::Value,
        serde_json::Value,
        f64,
        f64,
    )>,
    pub(crate) expected_series: Vec<f64>,
}

/// A node's published path and the cost folder it falls in.
pub(crate) struct CostFolderTestCase {
    pub(crate) description: &'static str,
    pub(crate) path: Option<&'static str>,
    pub(crate) expected_folder: &'static str,
}

pub(crate) struct PlanLoadFailureTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The error the location reports with its failed load; absent from an older location.
    pub(crate) load_error: Option<&'static str>,
    pub(crate) expected_message: &'static str,
}

pub(crate) struct LocationHealthFeedTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The topic each report reaches people's pages on: the failing sync, its completion, then a check-in.
    pub(crate) expected_topics: [&'static str; 3],
}

#[derive(Debug)]
pub(crate) struct RepublishLoadTestCase {
    pub(crate) description: &'static str,
    pub(crate) nodes: usize,
    /// The whole-snapshot decodes, catalogs and node-state bodies the republish makes, whatever the readers do meanwhile; it must make one of each to catch up.
    pub(crate) expected_copies: [usize; 3],
    pub(crate) expected_slowest_livez_ms_at_most: u64,
    /// The most consecutive samples, taken every 50 ms on the sampler's own thread, that may see one session idle between the same two statements.
    pub(crate) expected_idle_samples_at_most: u64,
}

/// A location's runs page beside a second location's runs: the expected active, queued and queue counts.
#[derive(Debug)]
pub(crate) struct RunPageTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: crate::control_store::tests::store_test_types::Backend,
    pub(crate) expected_counts: (u64, u64, u64),
}

/// A runs page under child, requester and node filters: the status and counts by filter, the parent run's children and the two-node status.
pub(crate) struct RunPageFilterTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: crate::control_store::tests::store_test_types::Backend,
    pub(crate) expected_counts: serde_json::Value,
    pub(crate) expected_children: Vec<String>,
    pub(crate) expected_two_node_status: u16,
}

/// One republish under load: the whole-snapshot copies it made, `/livez`'s slowest answer, and the most samples that saw one session idle in a transaction between the same two statements, with that gap's longest wall time.
#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct RepublishLoad {
    pub(crate) nodes: usize,
    /// Whole snapshots decoded, each holding every definition.
    pub(crate) decoded_snapshots: usize,
    /// Node catalogs built from a decoded snapshot.
    pub(crate) built_catalogs: usize,
    /// Node-state response bodies serialized; readers share each one.
    pub(crate) states_bodies: usize,
    pub(crate) slowest_livez_ms: u64,
    pub(crate) livez_answers: u64,
    pub(crate) idle_samples: u64,
    pub(crate) longest_idle_in_transaction_ms: u64,
    pub(crate) caught_up: bool,
}

pub(crate) struct LocationReadTransactionsTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The writer turns a watermark, sync-due, statistics-due or preview-copy read by the location's reader takes.
    pub(crate) expected_writer_turns: usize,
}

pub(crate) struct ReadTransactionTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// A read the person may not make, and one after their role is revoked.
    pub(crate) expected_refused: reqwest::StatusCode,
    /// A read whose audit record could not be written: no data.
    pub(crate) expected_unaudited: reqwest::StatusCode,
    /// A permitted read, including one made while a writer holds the store.
    pub(crate) expected_answered: reqwest::StatusCode,
}

pub(crate) struct RunCheckEvidenceTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Each check result's name, count, what the count counts and how many rows were kept, by name.
    pub(crate) expected_checks: Vec<(&'static str, i64, &'static str, Option<i64>)>,
    /// Each check result's name and whether it says its build let the failure through, by name.
    pub(crate) expected_ignored: Vec<(&'static str, Option<bool>)>,
    /// The kept rows of the `unique` result: every key in sorted order, and the cells aligned to them.
    pub(crate) expected_columns: Vec<&'static str>,
    pub(crate) expected_rows: serde_json::Value,
}

/// The transactions each person read begins, in order, on one backend.
pub(crate) struct RecordedTransactionsTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// A page or a search of a run's output: one read, then its audit record.
    pub(crate) expected_audited_read: [dagnet_store::store::models::TransactionMode; 2],
    /// A download: the first batch in the audited read, the next authorized in its own read.
    pub(crate) expected_download: [dagnet_store::store::models::TransactionMode; 3],
    /// A sensor, plan, republish or acknowledgement read: one read transaction.
    pub(crate) expected_plain_read: [dagnet_store::store::models::TransactionMode; 1],
}

pub(crate) struct DriftedWorkerTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// How the worker's project differs from the snapshot its run pinned.
    pub(crate) drift: fn(&mut crate::snapshots::models::SnapshotInput),
    /// What a person asks of the run before its worker starts, such as a cancel.
    pub(crate) requested: Vec<crate::runs::models::RunChange>,
    pub(crate) expected_status: dagnet_server::groups::models::RunStatus,
    pub(crate) expected_reason: Option<&'static str>,
}

/// A person plans `build orders` again while their first plan of it is unfinished, then another command with every place in the target's queue taken.
pub(crate) struct PlanReplaceTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Whether the first plan asked for a fresh plan.
    pub(crate) first_fresh: bool,
    /// Whether the location has taken the first plan when the person plans again.
    pub(crate) claimed: bool,
    /// Whether the target published again before the person planned the same command again.
    pub(crate) republished: bool,
    /// Whether planning the same command again follows the first plan, rather than replacing it.
    pub(crate) expected_followed: bool,
    /// The command planned again, and whether it asks for a fresh plan; either way it differs from the first plan.
    pub(crate) replacement: (&'static [&'static str], bool),
    /// Whether the location's late result and progress on the replaced plan are refused; `None` when it never took it.
    pub(crate) expected_late_reports_fenced: Option<bool>,
}

/// People queue plans on one target; each reads their own before and after a location takes the oldest.
pub(crate) struct PlanQueuePositionTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// How many people queue a plan.
    pub(crate) queued: i64,
    /// The step each requester reads while every plan waits, oldest first.
    pub(crate) expected_waiting: &'static [Option<&'static str>],
    /// The step each requester reads once a location took the oldest plan, oldest first.
    pub(crate) expected_after_claim: &'static [Option<&'static str>],
}

/// A plan's location stops reporting at some point; time steps in 5-second increments from its request.
pub(crate) struct StalledPlanTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Whether the location claims the plan when it is asked for.
    pub(crate) claimed: bool,
    /// The location reports progress every 5 seconds up to this second; `None` never reports any.
    pub(crate) progress_until: Option<i64>,
    /// The location instance checks in every 30 seconds up to this second; `None` never again.
    pub(crate) check_ins_until: Option<i64>,
    /// A read at this second still finds the plan waiting.
    pub(crate) pending_at: i64,
    /// The step that waiting read reports.
    pub(crate) expected_step: Option<&'static str>,
    /// A read at this second finds it failed with this message; `None` when it never fails.
    pub(crate) expected_failure: Option<(i64, &'static str)>,
}

/// A writer holds the store past a plan's progress limit while its location pings, or has gone silent, as seen from the holding server or another one.
pub(crate) struct WriterHoldStallTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Whether the location keeps reporting progress through the hold and after it.
    pub(crate) pings: bool,
    /// Whether reads, pings and stall checks go through a second server's own store handle.
    pub(crate) second_server: bool,
    /// Whether the hold ends in a commit; otherwise it is abandoned and rolls back.
    pub(crate) commits: bool,
    /// What a read at 100 seconds finds: `None` while the plan waits, else its failure message.
    pub(crate) expected_failure: Option<&'static str>,
}

/// A stalled plan nobody reads, scanned by the watchdog within and after the silence.
pub(crate) struct StalledWatchdogTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_code: &'static str,
}

/// A claimed republish whose location reports progress once and then stops.
pub(crate) struct StalledRepublishTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_step: &'static str,
    pub(crate) expected_error: &'static str,
}

pub(crate) struct GroupFreezeTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Each member's job and the nodes its plan counts as built by the members it waits for.
    pub(crate) expected_upstream: &'static [(&'static str, &'static [&'static str])],
    /// The dry run's error when one member's command is refused.
    pub(crate) expected_member_refusal: &'static str,
    /// Why the dry run says launching the group ad hoc is refused, in its launching permission.
    pub(crate) expected_launch_refusal: &'static str,
}

/// A location's run listing over HTTP on one backend, with run 3 of three unreadable.
pub(crate) struct UnreadableRunListingTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The IDs of the readable runs, newest first.
    pub(crate) expected_runs: Vec<serde_json::Value>,
    /// The marker's run ID and error.
    pub(crate) expected_unreadable: (serde_json::Value, serde_json::Value),
    /// The 200 body both run listings declare.
    pub(crate) expected_schema: serde_json::Value,
}

/// What a location and a worker name as their SQLBuild release, and what the server then does.
pub(crate) struct ReleaseHandshakeTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The `x-sqlbuild-version` both send; none for a release older than the header.
    pub(crate) sent: Option<&'static str>,
    /// The location's poll status, its refusal code and reason, and whether it claimed the work.
    pub(crate) expected_poll: (u16, Option<&'static str>, Option<&'static str>, bool),
    /// The worker's execution read status.
    pub(crate) expected_worker_status: u16,
    /// Whether the location's health names the refusal it received, which a second refusal within a minute, after another check-in, doesn't record again.
    pub(crate) expected_refusal_shown: bool,
}

/// One way a plan's requester stops waiting for it, or keeps waiting, and whether the server cancels it.
pub(crate) struct PlanAbandonTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Whether the location has taken the plan before its requester stops waiting.
    pub(crate) claimed: bool,
    /// Seconds since the plan was last read, or `None` for a plan never read, which counts from its request.
    pub(crate) read_seconds_ago: Option<i64>,
    /// Seconds since the requester said they left the plan's page, if they did.
    pub(crate) left_seconds_ago: Option<i64>,
    /// Whether the requester reads the plan again after the times above.
    pub(crate) read_again: bool,
    pub(crate) expected_cancelled: bool,
}

/// An expected plan state: its error code, if it ended, and whether its requester has left its page.
pub(crate) type ExpectedPlanState = (Option<&'static str>, bool);

pub(crate) struct PlanCancelTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Whether one more person's plan is refused while the target's queue is full.
    pub(crate) expected_queue_full: bool,
    /// The requester's plan after a colleague leaves and cancels it.
    pub(crate) expected_untouched: ExpectedPlanState,
    pub(crate) expected_left: ExpectedPlanState,
    /// The requester's plan once they read it after leaving.
    pub(crate) expected_read_again: ExpectedPlanState,
    /// The transactions a read right after that one takes: a recorded read is not written again within seconds.
    pub(crate) expected_reread: [dagnet_store::store::models::TransactionMode; 1],
    pub(crate) expected_cancelled: ExpectedPlanState,
    /// Whether planning the same command again takes the freed place with a new plan.
    pub(crate) expected_planned_anew: bool,
    pub(crate) expected_colleague_plan: ExpectedPlanState,
}

/// One location's plan slots claim queued plans in turn, each naming the plans the others hold.
pub(crate) struct HeldPlanTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// How many people queue a plan.
    pub(crate) queued: i64,
    /// Which queued plans, oldest first, each slot claims in turn while naming every plan claimed before it as held; `None` once none is left.
    pub(crate) expected_claims: &'static [Option<usize>],
}

/// A location's work loop and one of its plan slots poll in turn while a plan, then a connection check, wait on the target.
pub(crate) struct ScopedPollTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// What each poll claims, by kind, in the order the test polls: the loop with only the plan queued, the slot, the slot again holding its plan once the check is queued, then the loop.
    pub(crate) expected_claims: &'static [Option<&'static str>],
}

/// One request against a server with a Recall threshold, and what Recall kept of it.
pub(crate) struct ServerRequestTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The server's `server_request_threshold_ms`; `None` keeps the default.
    pub(crate) threshold: Option<std::time::Duration>,
    /// Statements run on the store before the request, such as a trigger that refuses Recall's row.
    pub(crate) store_setup: &'static [&'static str],
    /// The request's status, the `server_requests` rows of its route, and the requests the server dropped.
    pub(crate) expected_observed: (reqwest::StatusCode, Vec<RecordedRequest>, u64),
}

/// A Recall writer stopped while it stores one request and two more wait in its queue.
pub(crate) struct StoppedWriterTestCase {
    pub(crate) description: &'static str,
    /// The requests it counted as dropped, the `server_requests` rows it left, and whether it finished at once.
    pub(crate) expected_observed: (u64, usize, bool),
}

/// One `server_requests` row, with the location's ID in its path written `{location_id}`.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct RecordedRequest {
    pub(crate) method: String,
    pub(crate) path: String,
    pub(crate) status: Option<i64>,
    pub(crate) person_id: Option<String>,
    pub(crate) target: Option<String>,
    /// The row names this server, under its `server/<id>` invocation, and the snapshot the request read.
    pub(crate) names_server_and_snapshot: bool,
    /// Its breakdown counts store statements and response bytes.
    pub(crate) counted: bool,
}

/// A proxy to the test PostgreSQL whose flows can be silenced: they stop forwarding but stay open, as a half-open connection does.
pub(crate) struct SilencingProxy {
    pub(crate) pool: sqlx_postgres::PgPool,
    pub(crate) silence: tokio::sync::watch::Sender<bool>,
    pub(crate) task: tokio::task::JoinHandle<()>,
}

pub(crate) struct ChangeRelayTestCase {
    pub(crate) description: &'static str,
    pub(crate) payloads: &'static [&'static str],
    pub(crate) silence_listener: bool,
    pub(crate) expected_relay_running: bool,
}

/// A run claimed and launched on a store, with a token its worker can start it with.
pub(crate) struct LaunchedRun {
    pub(crate) location: Uuid,
    pub(crate) baseline: crate::snapshots::models::SnapshotInput,
    pub(crate) identity: (Uuid, Uuid),
    pub(crate) bearer: String,
    pub(crate) holder: tokio::task::JoinHandle<()>,
}

pub(crate) struct ReissuedCredentialTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Whether a report on the earlier launch's credential is refused as unauthenticated, whether the same report on the relaunch's credential is applied, and whether the run's observation shows the interruption while the run waits to start and once it started.
    pub(crate) expected_outcome: (bool, bool, bool, bool),
}

pub(crate) struct HeldTargetTestCase {
    pub(crate) description: &'static str,
    /// Whether someone still watches the target when its change signal arrives.
    pub(crate) watched: bool,
    pub(crate) expected_refreshed: bool,
}

pub(crate) struct PushedStatesTestCase {
    pub(crate) description: &'static str,
    pub(crate) built: usize,
    pub(crate) expected_pushed: Option<usize>,
}

/// A live sink that keeps every row it is given.
#[derive(Clone, Debug, Default)]
pub(crate) struct RecordingSink(Arc<Mutex<Vec<RecallRow>>>);

impl RecordingSink {
    /// The rows the sink was given, in order.
    pub(crate) fn rows(&self) -> Vec<RecallRow> {
        self.0.lock().expect("sink rows").clone()
    }
}

impl RecallStoreOpener for RecordingSink {
    fn open(
        &self,
        _envelope: &RowEnvelope,
        _give_up: Instant,
    ) -> Result<Box<dyn RecallStore>, StoreError> {
        Ok(Box::new(self.clone()))
    }

    fn batch_rows(&self) -> usize {
        1_000
    }

    fn batch_window(&self) -> Duration {
        Duration::from_millis(10)
    }
}

impl RecallStore for RecordingSink {
    fn insert(&self, rows: &[RecallRow], _give_up: Instant) -> Result<InsertOutcome, StoreError> {
        self.0.lock().expect("sink rows").extend_from_slice(rows);
        Ok(InsertOutcome::default())
    }
}

/// One backend's page read measurement at one size of history.
pub(crate) struct PageReadsTestCase {
    pub(crate) description: &'static str,
    /// The `SQLBUILD_TEST_LOAD_GATE` value that runs this size.
    pub(crate) gate: &'static str,
    pub(crate) backend: crate::control_store::tests::store_test_types::Backend,
    pub(crate) dialect:
        &'static crate::control_store::tests::aged_store::test_types::AgedStoreDialect,
    /// Recall events in the store's history.
    pub(crate) events: i64,
    pub(crate) history: crate::control_store::tests::aged_store::test_types::AgedTargetHistory,
    /// Reads that don't answer, as `<page>: <status> <path>: <reason>`.
    pub(crate) expected_failed: &'static [&'static str],
    /// Pages not replayed, as `<page> (<visit>)`, as they name something the aged target has none of.
    pub(crate) expected_unresolved: &'static [&'static str],
}

/// What the replayed page reads name: the target, one of its history runs, models, jobs and the group.
pub(crate) struct AgedTarget {
    pub(crate) location: Uuid,
    pub(crate) run: Uuid,
    pub(crate) snapshot: Uuid,
    pub(crate) node_keys: Vec<String>,
    /// The first job's daily schedule.
    pub(crate) trigger: Uuid,
}

/// What one visit to one page cost: its reads as the server recorded them, and as the visitor received them.
#[derive(Debug, Default, Clone)]
pub(crate) struct PageCost {
    pub(crate) page: String,
    /// `first`, `refresh` or a tab's label.
    pub(crate) visit: String,
    /// Open tabs visiting at once.
    pub(crate) tabs: usize,
    /// Whether a group run was writing its progress meanwhile.
    pub(crate) during_run: bool,
    /// Requests across every tab, and those that didn't answer 200.
    pub(crate) requests: usize,
    pub(crate) failed: Vec<String>,
    pub(crate) statements: i64,
    pub(crate) store_ms: i64,
    /// Rows PostgreSQL read for the visit, from its table statistics, including the server recording the visit's requests and about one round of its health probe; `None` where they weren't taken.
    pub(crate) rows_read: Option<i64>,
    /// Response bytes as sent, gzip where the server compresses.
    pub(crate) bytes: usize,
    /// From the first request to the last answer, the slowest tab's.
    pub(crate) wall_ms: u128,
    /// The slowest single read and its time.
    pub(crate) slowest: (String, u128),
}

/// One backend's sidebar counts, as a viewer reads them.
pub(crate) struct NavCountsTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_counts: serde_json::Value,
}
