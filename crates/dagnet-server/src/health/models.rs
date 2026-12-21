use dagnet_store::store_notes::models::StoreRequest;
use std::sync::{Arc, Mutex};
use uuid::Uuid;
/// Where one API request's time went, gathered by the code it runs while it runs.
#[derive(Debug, Default)]
pub struct RequestTimings {
    /// The person the request was authenticated as.
    pub person_id: Mutex<Option<Uuid>>,
    /// What the control store noted while serving the request: its route, statements and writer turns.
    pub store: Arc<StoreRequest>,
    /// Microseconds spent waiting for the snapshot decode budget.
    pub decode_wait_micros: std::sync::atomic::AtomicU64,
    /// Snapshot nodes decoded, and their compressed bytes.
    pub decoded: (std::sync::atomic::AtomicU64, std::sync::atomic::AtomicU64),
    /// The first whole snapshot the request read, decoded or already cached.
    pub snapshot: Mutex<Option<Uuid>>,
}
use dagnet_store::causes::models::{ControlCause, ControlCauseCase, ControlTarget};
use std::collections::{BTreeMap, VecDeque};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use dagnet_store::store::models::ControlStore;
use dagnet_store::writer_summary::models::WriterSummary;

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
    pub version: String,
    pub started_at: DateTime<Utc>,
    /// Requests over the Recall threshold that were never stored: refused by the full queue, or in a batch the control database did not take.
    pub dropped_requests: Arc<std::sync::atomic::AtomicU64>,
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

/// `GET /api/health/details`: what administrators see beside the public report.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct HealthDetails {
    pub components: Vec<ComponentDetails>,
}

/// An active location and its instances' last report, as the control database probe reads them.
#[derive(Debug, Deserialize)]
pub struct StoredLocationReport {
    pub location_id: Uuid,
    pub name: String,
    pub last_seen_at: Option<DateTime<Utc>>,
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
        state.target = dagnet_store::causes::main::store_target::store_target(store);
        state.store = Some(store.clone());
    }

    /// `cause` at this server's control database. A pool wait that ran out reads as the reason the probe last learned by connecting itself, when the database refused it; otherwise as a full pool or an unreachable database.
    #[must_use]
    pub fn locate(&self, cause: ControlCause) -> ControlCause {
        let state = self.state();
        let pool_full = state
            .store
            .as_ref()
            .is_some_and(dagnet_store::store::main::pool_full::pool_full);
        let cause = cause.at(&state.target, pool_full);
        match &state.pool_wait_cause {
            Some(learned) if cause.waited_for_pool => learned.clone(),
            _ => cause,
        }
    }

    /// Record what refused the probe's own connection, or that nothing did: once the probe gets a connection, an earlier refusal no longer explains a pool wait.
    pub fn note_pool_wait(&self, cause: Option<ControlCause>) {
        let mut state = self.state();
        let target = state.target.clone();
        state.pool_wait_cause = cause.map(|cause| cause.at(&target, false));
    }

    /// A session lost between probes must remain visible for one full round.
    pub fn probe_succeeded(&self, at: DateTime<Utc>) {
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
    pub fn locations_seen(&self, stored: Vec<StoredLocationReport>) {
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

/// An event webhook this server can't deliver to: since when, and why; its events stay queued.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct FailingForwarding {
    /// Such as `Platform event forwarding`.
    pub name: String,
    pub since: DateTime<Utc>,
    pub reason: String,
    pub last_success_at: Option<DateTime<Utc>>,
}
impl ServerHealth {
    pub fn note_lease(&self, renewed_at: Option<tokio::time::Instant>) {
        self.state().lease_renewed_at = renewed_at;
    }
    pub fn scheduler_enabled(&self) -> bool {
        self.state().scheduler.is_some()
    }
    pub fn scheduler_failing(&self) -> bool {
        self.state()
            .scheduler
            .as_ref()
            .is_some_and(ComponentState::failing)
    }
    /// Latest failures, even if a later successful probe cleared the current problem.
    pub fn last_failures(&self) -> (Option<String>, Option<String>) {
        let state = self.state();
        let reason = |component: &ComponentState| {
            component
                .last_failure
                .as_ref()
                .map(|failure| failure.reason.clone())
        };
        (
            reason(&state.control_database),
            state.scheduler.as_ref().and_then(reason),
        )
    }
}
/// Where the control store keeps its data.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum StorageKind {
    Sqlite,
    Postgresql,
}

/// The control store's installation and schema, as recorded when it was created.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct InstallationRecord {
    pub storage: StorageKind,
    pub installed_at: DateTime<Utc>,
    /// Digest of the schema; a server starts only on the exact schema it creates.
    pub schema_checksum: String,
    pub schema_applied_at: DateTime<Utc>,
    /// The database's size on disk now: SQLite's main file, or the whole PostgreSQL database.
    pub store_bytes: i64,
}

/// The stored installation row.
#[derive(Debug, Deserialize)]
pub(crate) struct StoredInstallation {
    pub(crate) installed_at: DateTime<Utc>,
}

/// One schema component's stored checksum and when it was last applied.
#[derive(Debug, Deserialize)]
pub(crate) struct StoredSchemaComponent {
    pub(crate) component: String,
    pub(crate) checksum: String,
    pub(crate) applied_at: DateTime<Utc>,
}
/// One routed request, recorded even if its client leaves before the response.
#[derive(Debug)]
pub struct TimedRequest<R: crate::health::types::RequestRecorder> {
    pub recording: R,
    pub started: std::time::Instant,
    pub requested_at: DateTime<Utc>,
    /// The request's method, path without query string, and ID.
    pub asked: (String, String, Option<Uuid>),
    pub timings: std::sync::Arc<RequestTimings>,
    /// The response's status and exact body size, once the request is answered.
    pub answered: Option<(u16, Option<u64>)>,
}
impl<R: crate::health::types::RequestRecorder> Drop for TimedRequest<R> {
    fn drop(&mut self) {
        let took = self.started.elapsed();
        if !std::thread::panicking() {
            R::finish(self, took);
        }
    }
}
#[derive(Debug, Deserialize)]
pub struct InstallationHealth {
    pub installation_id: Uuid,
    /// Distinguishes one leaderless outage from the next.
    pub lease_expires_at: Option<chrono::DateTime<chrono::Utc>>,
    pub leader: i64,
}

#[derive(Debug, Deserialize)]
pub struct WatchdogTrigger<D> {
    pub trigger_id: Uuid,
    pub definition_json: D,
    pub next_due_at: Option<chrono::DateTime<chrono::Utc>>,
}
