//! What a server knows of its own health, kept in memory so it answers while the control database can't.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::store::models::ControlStore;

/// Which kind of control database failure an error is; the sentence people read follows from it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ControlCauseCase {
    /// The database host's name doesn't resolve.
    NameLookup,
    /// The connection was refused, timed out or dropped.
    Unreachable,
    /// The database refused the configured login.
    LoginRejected,
    /// The database has no free connections for this server.
    NoFreeConnections,
    /// The database is shutting down or starting up.
    Restarting,
    /// Every pooled connection stayed busy for the whole wait.
    PoolExhausted,
    /// Another process holds the SQLite database's lock.
    Locked,
    /// The database cut off a server session: a statement ran past its limit, or a transaction sat idle past its own.
    SessionCutOff,
    /// Any other control database error, read by its own message.
    Other,
}

/// A failed control database operation as it is reported: the sentence, its case and each cause's own message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ControlCause {
    pub case: ControlCauseCase,
    /// What people read, such as "Can't reach the control database: db.internal doesn't resolve (DNS)".
    pub message: String,
    /// The error and each of its sources, by their own messages; for administrators and the server log.
    pub chain: Vec<String>,
    /// Whether the same operation may succeed when retried.
    pub transient: bool,
    /// The pool's wait ran out, which is a full pool or a database that can't be reached.
    pub(crate) waited_for_pool: bool,
}

impl ControlCause {
    /// This cause at `target`, whose pool is `pool_full` or not, with the sentence that names it.
    #[must_use]
    pub fn at(self, target: &ControlTarget, pool_full: bool) -> Self {
        let case = match self.case {
            ControlCauseCase::Unreachable | ControlCauseCase::PoolExhausted
                if self.waited_for_pool =>
            {
                if pool_full {
                    ControlCauseCase::PoolExhausted
                } else {
                    ControlCauseCase::Unreachable
                }
            }
            case => case,
        };
        Self {
            case,
            message: crate::health::_helpers::sentence::sentence(case, target, &self.chain[0]),
            ..self
        }
    }

    /// Whether the control database can't be used while this lasts: a failure a retry may outlast, or a refused login.
    #[must_use]
    pub fn unavailable(&self) -> bool {
        self.transient || self.case == ControlCauseCase::LoginRejected
    }
}

/// Where the control database is, for the sentences that name it; read from its URL, never its password.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ControlTarget {
    pub host: Option<String>,
    pub port: Option<u16>,
    pub user: Option<String>,
    /// The pool's connection limit.
    pub connections: u32,
    /// How long a request waits for a pooled connection, in seconds.
    pub wait_seconds: u64,
}

/// A part of the server whose health is reported.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum HealthComponent {
    Server,
    ControlDatabase,
    Scheduler,
    Location,
    /// The server forwarding platform or security audit events to a webhook.
    EventForwarding,
    /// The scheduler's worker launcher, such as the Docker or Podman API it starts workers through.
    Launcher,
}

/// How a component, or the server as a whole, stands.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum HealthStatus {
    Healthy,
    /// Working, with a part that isn't: pages work and say what is affected.
    Degraded,
    /// The control database can't be used, so nothing that reads it works.
    Unavailable,
}

/// The newest failure of a component and the failures since it last worked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ComponentFailure {
    pub(crate) at: DateTime<Utc>,
    /// The first failure since the component last worked.
    pub(crate) since: DateTime<Utc>,
    pub(crate) reason: String,
    pub(crate) case: Option<ControlCauseCase>,
    pub(crate) chain: Vec<String>,
    /// The newest requests that failed this way, for finding them in the server log.
    pub(crate) request_ids: VecDeque<Uuid>,
}

/// One component's last success and last failure; it is failing while the failure is newer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ComponentState {
    pub(crate) last_success: Option<DateTime<Utc>>,
    pub(crate) last_failure: Option<ComponentFailure>,
}

/// A location as this server last saw it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SeenLocation {
    pub(crate) name: String,
    /// When any of its instances last reported; `None` before its first report.
    pub(crate) last_report: Option<DateTime<Utc>>,
}

/// Everything the health report is made from.
#[derive(Debug, Default)]
pub(crate) struct HealthState {
    pub(crate) target: ControlTarget,
    pub(crate) store: Option<ControlStore>,
    pub(crate) lease_renewed_at: Option<tokio::time::Instant>,
    pub(crate) cut_off_since_probe: bool,
    pub(crate) control_database: ComponentState,
    /// `None` when this server runs no scheduler.
    pub(crate) scheduler: Option<ComponentState>,
    pub(crate) locations: BTreeMap<Uuid, SeenLocation>,
    /// Each webhook this server forwards events to, by its name.
    pub(crate) forwarding: BTreeMap<String, ComponentState>,
    /// `None` when this server's scheduler launches no workers.
    pub(crate) launcher: Option<ComponentState>,
    /// What refused the probe's own connection after the pool's wait ran out with room to spare; cleared once the database answers.
    pub(crate) pool_wait_cause: Option<ControlCause>,
}

/// One server's in-memory health, shared by its API, scheduler and control database probe.
#[derive(Clone, Debug)]
pub struct ServerHealth {
    /// This server's ID, shared by its heartbeat and its scheduler lease.
    pub(crate) server_id: Uuid,
    pub(crate) state: Arc<Mutex<HealthState>>,
    pub(crate) version: String,
    pub(crate) started_at: DateTime<Utc>,
    /// Requests over the Recall threshold that were never stored: refused by the full queue, or in a batch the control database did not take.
    pub(crate) dropped_requests: Arc<std::sync::atomic::AtomicU64>,
}

/// The server row of the health report.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ServerSummary {
    pub version: String,
    pub started_at: DateTime<Utc>,
    pub uptime_seconds: i64,
}

/// One component as anyone may see it: its state, since when, and a short reason.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ComponentHealth {
    pub component: HealthComponent,
    /// What people call it: "Control database", "Scheduler", or a location's name.
    pub name: String,
    /// The location this row is about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location_id: Option<Uuid>,
    pub status: HealthStatus,
    /// When it stopped being healthy.
    pub since: Option<DateTime<Utc>>,
    pub reason: Option<String>,
    /// The control database failure's case, when that is the reason.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub case: Option<ControlCauseCase>,
    /// When it last worked; for a location, its last report.
    pub last_success: Option<DateTime<Utc>>,
    pub last_failure: Option<DateTime<Utc>>,
}

/// `GET /api/health`: every component's state, readable without signing in and without the control database.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct HealthReport {
    /// Milliseconds since this scheduler acquired or renewed leadership.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lease_age_ms: Option<u64>,
    /// Elapsed milliseconds of the current local writer turn, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub writer_held_ms: Option<u64>,
    /// The worst component's: unavailable when the control database is, degraded when anything else isn't healthy.
    pub status: HealthStatus,
    pub checked_at: DateTime<Utc>,
    /// How often a client should ask again while the server isn't healthy, in seconds.
    pub retry_seconds: u64,
    pub server: ServerSummary,
    pub components: Vec<ComponentHealth>,
}

/// One component's details for administrators: where it is, each cause's message, and the failed requests.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ComponentDetails {
    pub component: HealthComponent,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location_id: Option<Uuid>,
    /// The control database's host and port.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    pub error_chain: Vec<String>,
    pub request_ids: Vec<Uuid>,
    /// The control database's writer held longer than a location's progress ping interval in this server, such as `/api/locations/{location_id}/targets/{target}/metadata has held the writer lock for 12 s`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub writer_hold: Option<String>,
    /// This server's control database writes over the last minute, when it made any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub writer_summary: Option<WriterSummary>,
}

/// One server's control database writes over the last minute: how many writers wait for a turn, and how long writers waited for their turn and held the writer lock, overall and by operation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct WriterSummary {
    /// This server's over-budget writes since midnight UTC or server start, whichever came later.
    #[serde(default)]
    pub over_budget_today: u64,
    /// Longest completed hold in the past hour, in milliseconds.
    pub longest_hour_ms: Option<u64>,
    pub longest_hour_operation: Option<String>,
    pub longest_hour_ended_at: Option<DateTime<Utc>>,
    /// How far back the summary looks, in seconds.
    pub window_seconds: u64,
    /// Writers waiting for a turn now.
    pub waiting: u64,
    /// The most writers waiting at once.
    pub peak_waiting: u64,
    /// Turns writers asked for.
    pub turns: u64,
    /// How long writers waited for their turn, in milliseconds.
    pub wait_ms: WriterTimes,
    /// How long writers held the writer lock, in milliseconds.
    pub hold_ms: WriterTimes,
    /// The same by operation, the longest total wait and hold first.
    pub operations: Vec<WriterOperationSummary>,
}

/// One operation's control database writes over the last minute.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct WriterOperationSummary {
    /// The API route the writes served, or `background work`.
    pub operation: String,
    pub turns: u64,
    pub wait_ms: WriterTimes,
    pub hold_ms: WriterTimes,
}

/// The median, 95th percentile and longest of some writer times, in whole milliseconds; all zero when there were none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct WriterTimes {
    pub p50: u64,
    pub p95: u64,
    pub max: u64,
}

/// `GET /api/health/details`: what administrators see beside the public report.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct HealthDetails {
    pub components: Vec<ComponentDetails>,
}

/// An active location and its instances' last report, as the control database probe reads them.
#[derive(Debug, Deserialize)]
pub(crate) struct StoredLocationReport {
    pub(crate) location_id: Uuid,
    pub(crate) name: String,
    pub(crate) last_seen_at: Option<DateTime<Utc>>,
}

impl ComponentState {
    /// Whether its newest failure is newer than its newest success.
    pub(crate) fn failing(&self) -> bool {
        self.last_failure
            .as_ref()
            .is_some_and(|failure| self.last_success.is_none_or(|success| failure.at > success))
    }

    pub(crate) fn succeed(&mut self, at: DateTime<Utc>) {
        self.last_success = Some(self.last_success.map_or(at, |success| success.max(at)));
    }

    /// Record a failure and return since when the component has been failing.
    pub(crate) fn fail(&mut self, failure: ComponentFailure) -> DateTime<Utc> {
        let failing = self.failing();
        let mut failure = failure;
        if let Some(previous) = self.last_failure.take().filter(|_| failing) {
            failure.since = previous.since;
            let mut request_ids = previous.request_ids;
            request_ids.extend(failure.request_ids);
            while request_ids.len() > crate::health::constants::KEPT_REQUEST_IDS {
                request_ids.pop_front();
            }
            failure.request_ids = request_ids;
        }
        let since = failure.since;
        self.last_failure = Some(failure);
        since
    }
}

impl Default for ServerHealth {
    fn default() -> Self {
        Self::new("", false)
    }
}

impl ServerHealth {
    /// A server's health from its start, with a scheduler row when it runs one.
    #[must_use]
    pub fn new(version: &str, scheduler: bool) -> Self {
        Self {
            server_id: Uuid::now_v7(),
            state: Arc::new(Mutex::new(HealthState {
                scheduler: scheduler.then(ComponentState::default),
                ..HealthState::default()
            })),
            version: version.to_owned(),
            started_at: Utc::now(),
            dropped_requests: Arc::default(),
        }
    }

    /// The ID this server checks in and holds the scheduler lease under.
    #[must_use]
    pub const fn server_id(&self) -> Uuid {
        self.server_id
    }

    pub(crate) fn state(&self) -> std::sync::MutexGuard<'_, HealthState> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Name the control database the sentences mention.
    pub fn set_target(&self, target: ControlTarget) {
        self.state().target = target;
    }

    /// The opened store, which names the database and whose pool tells a full pool from an unreachable database.
    pub fn attach_store(&self, store: &ControlStore) {
        let mut state = self.state();
        state.target = crate::health::_helpers::store_target::store_target(store);
        state.store = Some(store.clone());
    }

    /// `cause` at this server's control database. A pool wait that ran out reads as the reason the probe last learned by connecting itself, when the database refused it; otherwise as a full pool or an unreachable database.
    #[must_use]
    pub fn locate(&self, cause: ControlCause) -> ControlCause {
        let state = self.state();
        let pool_full = state
            .store
            .as_ref()
            .is_some_and(crate::health::_helpers::pool::pool_full);
        let cause = cause.at(&state.target, pool_full);
        match &state.pool_wait_cause {
            Some(learned) if cause.waited_for_pool => learned.clone(),
            _ => cause,
        }
    }

    /// Record what refused the probe's own connection, or that nothing did: once the probe gets a connection, an earlier refusal no longer explains a pool wait.
    pub(crate) fn note_pool_wait(&self, cause: Option<ControlCause>) {
        let mut state = self.state();
        let target = state.target.clone();
        state.pool_wait_cause = cause.map(|cause| cause.at(&target, false));
    }

    /// A session lost between probes must remain visible for one full round.
    pub(crate) fn probe_succeeded(&self, at: DateTime<Utc>) {
        let mut state = self.state();
        if !std::mem::take(&mut state.cut_off_since_probe) {
            state.control_database.succeed(at);
        }
    }

    pub fn control_succeeded(&self, at: DateTime<Utc>) {
        let mut state = self.state();
        state.pool_wait_cause = None;
        state.control_database.succeed(at);
    }

    /// Record a control database failure, from `request_id` when a request met it; returns since when it has been failing.
    pub fn control_failed(
        &self,
        cause: &ControlCause,
        (at, request_id): (DateTime<Utc>, Option<Uuid>),
    ) -> DateTime<Utc> {
        let mut state = self.state();
        state.cut_off_since_probe |= matches!(cause.case, ControlCauseCase::SessionCutOff);
        state.control_database.fail(ComponentFailure {
            at,
            since: at,
            reason: cause.message.clone(),
            case: Some(cause.case),
            chain: cause.chain.clone(),
            request_ids: request_id.into_iter().collect(),
        })
    }

    /// The control database's failure while it is failing, as a cause a response can carry.
    #[must_use]
    pub fn control_cause(&self) -> Option<ControlCause> {
        let state = self.state();
        let database = &state.control_database;
        let failure = database
            .last_failure
            .as_ref()
            .filter(|_| database.failing())?;
        Some(ControlCause {
            case: failure.case.unwrap_or(ControlCauseCase::Other),
            message: failure.reason.clone(),
            chain: failure.chain.clone(),
            transient: true,
            waited_for_pool: false,
        })
    }

    /// Since when the control database has been failing, if it is.
    #[must_use]
    pub fn control_failing_since(&self) -> Option<DateTime<Utc>> {
        let state = self.state();
        let database = &state.control_database;
        database
            .failing()
            .then(|| database.last_failure.as_ref().map(|failure| failure.since))
            .flatten()
    }

    pub fn scheduler_succeeded(&self, at: DateTime<Utc>) {
        if let Some(scheduler) = self.state().scheduler.as_mut() {
            scheduler.succeed(at);
        }
    }

    /// Record a failed scheduler cycle, with the control database's cause when it was the reason.
    pub fn scheduler_failed(
        &self,
        reason: &str,
        (at, cause): (DateTime<Utc>, Option<&ControlCause>),
    ) {
        if let Some(scheduler) = self.state().scheduler.as_mut() {
            scheduler.fail(ComponentFailure {
                at,
                since: at,
                reason: reason.to_owned(),
                case: cause.map(|cause| cause.case),
                chain: cause.map(|cause| cause.chain.clone()).unwrap_or_default(),
                request_ids: VecDeque::new(),
            });
        }
    }

    /// The webhook `name` delivered what it had at `at`.
    pub fn forwarding_succeeded(&self, name: &str, at: DateTime<Utc>) {
        self.state()
            .forwarding
            .entry(name.to_owned())
            .or_default()
            .succeed(at);
    }

    /// The webhook `name` couldn't deliver at `at`, because of `reason`; its events stay queued.
    pub fn forwarding_failed(&self, name: &str, (reason, at): (&str, DateTime<Utc>)) {
        self.state()
            .forwarding
            .entry(name.to_owned())
            .or_default()
            .fail(ComponentFailure {
                at,
                since: at,
                reason: reason.to_owned(),
                case: None,
                chain: Vec::new(),
                request_ids: VecDeque::new(),
            });
    }

    /// This server's scheduler launches workers, so the report shows its launcher.
    pub fn track_launcher(&self) {
        self.state().launcher.get_or_insert_default();
    }

    /// The worker launcher answered every request of the scheduler cycle at `at`.
    pub fn launcher_succeeded(&self, at: DateTime<Utc>) {
        if let Some(launcher) = self.state().launcher.as_mut() {
            launcher.succeed(at);
        }
    }

    /// A worker launcher request failed at `at`, because of `reason`; the scheduler retries it.
    pub fn launcher_failed(&self, reason: &str, at: DateTime<Utc>) {
        self.state()
            .launcher
            .get_or_insert_default()
            .fail(ComponentFailure {
                at,
                since: at,
                reason: reason.to_owned(),
                case: None,
                chain: Vec::new(),
                request_ids: VecDeque::new(),
            });
    }

    /// A location's instance reported at `at`.
    pub fn location_reported(&self, location_id: Uuid, at: DateTime<Utc>) {
        if let Some(location) = self.state().locations.get_mut(&location_id) {
            location.last_report = Some(location.last_report.map_or(at, |last| last.max(at)));
        }
    }

    /// The active locations as the control database has them, keeping any newer report seen here.
    pub(crate) fn locations_seen(&self, stored: Vec<StoredLocationReport>) {
        let mut state = self.state();
        let previous = std::mem::take(&mut state.locations);
        state.locations = stored
            .into_iter()
            .map(|location| {
                let seen = previous
                    .get(&location.location_id)
                    .and_then(|seen| seen.last_report);
                let last_report = seen.max(location.last_seen_at);
                (
                    location.location_id,
                    SeenLocation {
                        name: location.name,
                        last_report,
                    },
                )
            })
            .collect();
    }
}

/// A server session PostgreSQL cut off: a statement that ran past its limit, or a transaction left idle past its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SessionCutOff {
    pub(crate) at: DateTime<Utc>,
    /// The transaction sat idle past its limit, rather than a statement running past its own.
    pub(crate) idle: bool,
    pub(crate) error: String,
}

/// The cut-off sessions not yet reported, oldest first, each with the database it belongs to.
#[derive(Debug)]
pub(crate) struct SessionCutOffs {
    pub(crate) pending: Mutex<Vec<(String, SessionCutOff)>>,
}

impl SessionCutOffs {
    pub(crate) const fn new() -> Self {
        Self {
            pending: Mutex::new(Vec::new()),
        }
    }
}

/// Where one API request's time went, gathered by the code it runs while it runs.
#[derive(Debug, Default)]
pub(crate) struct RequestTimings {
    /// The route template the request matched, such as `/api/runs/{run_id}`.
    pub(crate) route: Mutex<Option<String>>,
    /// The person the request was authenticated as.
    pub(crate) person_id: Mutex<Option<Uuid>>,
    /// Control store statements, and the microseconds they took.
    pub(crate) store: (std::sync::atomic::AtomicU64, std::sync::atomic::AtomicU64),
    /// Microseconds spent waiting for the snapshot decode budget.
    pub(crate) decode_wait_micros: std::sync::atomic::AtomicU64,
    /// Snapshot nodes decoded, and their compressed bytes.
    pub(crate) decoded: (std::sync::atomic::AtomicU64, std::sync::atomic::AtomicU64),
    /// The first whole snapshot the request read, decoded or already cached.
    pub(crate) snapshot: Mutex<Option<Uuid>>,
    /// Control store writer turns the request took, the microseconds it waited for them in all, and its longest single wait; a wait counts until the writer could start, or until it failed to.
    pub(crate) writer: (
        std::sync::atomic::AtomicU64,
        std::sync::atomic::AtomicU64,
        std::sync::atomic::AtomicU64,
    ),
}

/// How long an API request takes before the server logs where its time went; one second unless the server config sets `slow_request_ms`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlowRequestLimit(pub std::time::Duration);

impl Default for SlowRequestLimit {
    fn default() -> Self {
        Self(crate::health::constants::DEFAULT_SLOW_REQUEST)
    }
}

/// How long an API request takes before the server records it in Recall's `server_requests`; one second unless the server config sets `server_request_threshold_ms`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServerRequestThreshold(pub std::time::Duration);

impl Default for ServerRequestThreshold {
    fn default() -> Self {
        Self(crate::health::constants::DEFAULT_SERVER_REQUEST_THRESHOLD)
    }
}

/// Installation configuration: how many days the control database keeps recorded requests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServerRequestRetention {
    days: u16,
}

impl ServerRequestRetention {
    pub fn days(days: u16) -> Result<Self, crate::store::errors::ControlError> {
        if days == 0 {
            return Err(crate::store::errors::ControlError::Invalid(
                "[retention] server_request_days must be between 1 and 65535".into(),
            ));
        }
        Ok(Self { days })
    }

    pub(crate) fn cutoff(self, now: DateTime<Utc>) -> DateTime<Utc> {
        now - chrono::Duration::days(i64::from(self.days))
    }
}

impl Default for ServerRequestRetention {
    fn default() -> Self {
        Self {
            days: crate::health::constants::DEFAULT_SERVER_REQUEST_DAYS,
        }
    }
}

/// Where a timed request goes once it reaches a limit: the server log at `slow`, and Recall at `recall`, through a queue the server's Recall writer drains; a request the full queue refuses is counted in `dropped`.
#[derive(Clone, Debug)]
pub(crate) struct RequestRecording {
    pub(crate) slow: std::time::Duration,
    pub(crate) recall: std::time::Duration,
    pub(crate) server_id: Uuid,
    pub(crate) queue:
        tokio::sync::mpsc::Sender<sqlbuild_recall::records::models::ServerRequestFacts>,
    pub(crate) dropped: Arc<std::sync::atomic::AtomicU64>,
}

/// One API request being timed. Dropping it logs the request if it took the server's slow-request limit or longer, and records it in Recall if it took the Recall threshold or longer, so a request that ends unanswered, such as when its client goes away, is kept too; nothing is kept while a panic unwinds.
#[derive(Debug)]
pub(crate) struct TimedRequest {
    pub(crate) recording: RequestRecording,
    pub(crate) started: std::time::Instant,
    pub(crate) requested_at: DateTime<Utc>,
    /// The request's method, path without query string, and ID.
    pub(crate) asked: (String, String, Option<Uuid>),
    pub(crate) timings: std::sync::Arc<RequestTimings>,
    /// The response's status and exact body size, once the request is answered.
    pub(crate) answered: Option<(u16, Option<u64>)>,
}

impl Drop for TimedRequest {
    fn drop(&mut self) {
        let took = self.started.elapsed();
        let RequestRecording { slow, recall, .. } = self.recording;
        if (took < slow && took < recall) || std::thread::panicking() {
            return;
        }
        let request = crate::health::main::_request_facts::request_facts(self, took);
        if took >= slow {
            crate::health::main::_log_slow_request::log_slow_request(&request, &self.timings);
        }
        if took >= recall && self.recording.queue.try_send(request).is_err() {
            self.recording
                .dropped
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
}
