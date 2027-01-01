//! Platform health is a typed stream of observations, independent of user code.

use crate::plan_reads::models::PlanModelDiff;
use crate::runs::models::{PlanJob, RunAuditFailure, RunFailureCause, RunLogRetention, RunTrigger};
use crate::sensors::types::SensorEvaluationRequest;
use crate::snapshots::models::SnapshotRetention;
use crate::warehouse_metadata::models::{
    StateHistoryRetention, StatisticsRetention, WarehouseHistoryKind, WarehouseStateLocation,
};
use chrono::{DateTime, Utc};
use dagnet_api::api::models::ControlClient;
use dagnet_auth::credentials::models::AuditRetention;
use dagnet_server::acknowledgements::models::{ProblemTier, SkippedEvent};
use dagnet_server::discovered_sets::models::DiscoveredSetStatus;
use dagnet_server::events::models::ServerCheckIn;
use dagnet_server::group_outcomes::models::JobGroupRootFailure;
use dagnet_server::location_health::main::current_instance::current_instance;
use dagnet_server::location_health::models::{CurrentInstance, Observation};
use dagnet_server::platform::models::WorkProgress;
use dagnet_server::problems::models::{
    BrokenLocation, DroppedCalendarTimes, LowCalendar, OverdueTick, RecheckedSensor, SkippedTrigger,
};
use dagnet_server::runs::models::RunKind;
use dagnet_server::runs::models::RunNodeFailure;
use dagnet_server::runs::models::RunOutcome;
use dagnet_server::sensors::models::SensorFunctionOutcome;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use uuid::Uuid;

/// Every retention horizon one server's maintenance role enforces.
#[derive(Clone, Debug, Default)]
pub struct RetentionPolicies {
    pub audit: AuditRetention,
    pub statistics: StatisticsRetention,
    pub snapshots: SnapshotRetention,
    pub run_logs: RunLogRetention,
    pub state_history: StateHistoryRetention,
    pub server_requests: crate::health::models::ServerRequestRetention,
    /// The output store and how many days a finished run's output stays in it; `None` keeps no output.
    pub run_output: Option<(dagnet_server::run_output::models::OutputStore, u16)>,
}

/// One verified upload, still pending or already bound to a generation.
#[derive(Debug, Serialize, Deserialize)]
pub struct Checkout {
    pub snapshot_id: Uuid,
    pub source: dagnet_store::snapshots::models::Source,
}

/// One pooled outbound connection; the location never receives a store handle.
#[derive(Clone, Debug)]
pub struct LocationWorkClient {
    pub(crate) connection: ControlClient,
    pub(crate) work_url: reqwest::Url,
    pub(crate) location_id: Uuid,
}

/// Locations report bounded facts, never connection strings; a failed warehouse read carries only its redacted error text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum LocationHealth {
    Heartbeat {},
    CompileFailed {
        generation: i64,
        /// The configured rules' findings when they failed the load; absent for other failures and from older locations.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rules: Option<LocationRuleFailure>,
        /// Why the load failed, redacted and bounded; absent from older locations.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<String>,
        /// The commit the location's project was at; absent outside Git and from older locations.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        git_revision: Option<String>,
        /// The image the location runs in; absent without one, as under `sqb dev`, and from older locations.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        image_id: Option<String>,
    },
    Connection {
        generation: i64,
        healthy: bool,
        /// Why the location checked; absent from older locations, which checked only after publishing.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        trigger: Option<ConnectionCheckTrigger>,
        /// How long the check took; absent from older locations.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        elapsed_millis: Option<u64>,
    },
    /// The providers whose required secrets the location's environment leaves unset.
    ProviderSecrets {
        generation: i64,
        /// Unset secrets of providers the target doesn't allow to miss them; above zero is a health problem.
        missing: u64,
        /// Every provider missing a secret, including those the target allows; names only, never values.
        providers: Vec<MissingProviderSecrets>,
    },
    /// The discovered sets a publication used; a failed set keeps serving its last good items.
    Discovery {
        generation: i64,
        sets: Vec<DiscoveryHealth>,
    },
    /// The location's plan of what changed on the current snapshot failed, derived by the server from that plan, never reported by a location.
    ChangePlanFailed {
        generation: i64,
        reason: String,
    },
    /// What each lifecycle event sink of one of the location's interpreters delivered since its last report.
    SinkDeliveries {
        sinks: Vec<crate::runs::models::SinkDelivery>,
    },
    /// Jobs and groups this server's `pool_caps` clamp, derived by the server, never reported by a location.
    PoolCapped {
        generation: i64,
        jobs: Vec<dagnet_server::location_health::models::PoolCapWarning>,
    },
    /// What the location's newest pass of copying finished server runs' Recall into the target's own store found; only a target with Recall enabled reports it.
    RecallDelivery {
        /// Invocations the pass listed that the store lacked when it ended.
        missing: u64,
        /// The server's `run_log_days` the pass's listing windows came from; absent from reports of passes that listed every run.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        run_log_days: Option<u16>,
        /// Where the store's retention began for the pass's listing, which places the daily slice it read; absent from reports of locations that do not send it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        since: Option<DateTime<Utc>>,
        /// When the run of the oldest of those ended; the server prunes it by that time plus its run log retention.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        oldest_missing_at: Option<DateTime<Utc>>,
        /// Invocations the pass copied.
        delivered: u64,
        /// Of those, invocations whose run process never recorded their header, copied with one from their first heartbeat and marked `history_incomplete`; absent when none.
        #[serde(
            default,
            skip_serializing_if = "crate::platform::_helpers::location::health_events::is_zero"
        )]
        incomplete: u64,
        /// Why the pass stopped early, redacted and bounded; absent when it finished.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
    WarehouseSync {
        generation: i64,
        location: WarehouseStateLocation,
        table: WarehouseHistoryKind,
        failure: Option<WarehouseSyncFailure>,
        records_sent: u64,
        elapsed_millis: u64,
        /// A failed read's warehouse error, redacted and bounded; absent otherwise.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<String>,
        /// Why a read failed, in closed terms; the location's log has the warehouse's message.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        read_failure: Option<WarehouseReadFailure>,
        /// Rows, or statistics relations, the failed read asked for.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        page_limit: Option<u64>,
        /// Where the synchronization this report belongs to has got to; absent from older locations.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        progress: Option<WarehouseSyncProgress>,
        /// On the report that completes or stops a sync, when the next safety sync is due unless a run ends first; absent otherwise, where no timed sync follows, and from older locations.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        next_sync_at: Option<DateTime<Utc>>,
        /// On the report of a table's last delivered page, the records the server then mirrored of that table across the target's state locations.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mirrored_records: Option<u64>,
        /// While the sync fails, when its first failure in a row was; absent once it works and from older locations.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        failing_since: Option<DateTime<Utc>>,
        /// On a failure the sync retries, when it tries again and how many seconds it waits.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        retry_at: Option<DateTime<Utc>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        retry_seconds: Option<u64>,
    },
    /// The location compiled `generation` and is sending it to the server; its connection check or failed load ends the publication.
    Publishing {
        generation: i64,
    },
}

/// A location's published generation, as its interpreter hands it to the supervisor.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PublishedGeneration {
    pub record: SnapshotRecord,
    /// Only locations with calendar schedules need to poll for renewals.
    pub renew_calendars: bool,
    /// The state locations its nodes write.
    pub state_locations: Vec<WarehouseStateLocation>,
    /// The providers whose required secrets the location's environment leaves unset.
    pub missing_secrets: Vec<MissingProviderSecrets>,
    /// For each provider missing secrets, the node keys that use it and then those that read them.
    pub secrets_needed_by: BTreeMap<String, Vec<String>>,
}

/// A provider whose required secrets are unset: what is missing and which nodes need it, never a value.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct MissingProviderSecrets {
    pub provider: String,
    /// The provider's file, relative to the project directory.
    pub path: String,
    pub settings: Vec<dagnet_server::dev_events::models::MissingProviderSetting>,
    /// Snapshot node keys that run the provider, such as `source:raw_payments`.
    pub nodes: Vec<String>,
    /// The target's `allow_missing_secrets` lists the provider, so its location shows a note, not a problem.
    pub allowed: bool,
}

/// One discovered set as a location's health names it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct DiscoveryHealth {
    pub name: String,
    pub status: DiscoveredSetStatus,
    /// Why the newest attempt failed, secrets masked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// How many items the set serves: its newest result, or the last good one after a failure.
    pub items: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_good_at: Option<DateTime<Utc>>,
}

/// The stage a warehouse sync failed at; only a failed read also reports its redacted error.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum WarehouseSyncFailure {
    Watermark,
    Read,
    Delivery,
    /// Another process, such as a DuckDB build, holds the warehouse file; the sync waits for it.
    Busy,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct LocationHealthReport {
    pub event_id: Uuid,
    pub session_id: Uuid,
    pub target: String,
    pub health: LocationHealth,
}

/// Narrows a location's health history to one target, so other targets' traffic cannot crowd it out.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LocationHealthQuery {
    pub target: Option<String>,
}

/// Receipt time belongs to the server; consumers derive freshness rather than storing availability.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct LocationHealthObservation {
    pub received_at: DateTime<Utc>,
    pub report: LocationHealthReport,
}

/// A target's health as people read it: its state, computed only here, and the newest observations it was computed from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct PersonLocationHealth {
    pub state: LocationState,
    /// The target's health as every page shows it: its worst open fact, and whether it stops runs.
    pub verdict: LocationVerdict,
    /// The run-history sync now: a request waiting for the location, the sync running, and whether it stalled.
    pub warehouse_sync: WarehouseSyncState,
    /// Newest first, with this server's pool-cap warning on the current snapshot.
    pub observations: Vec<LocationHealthObservation>,
    /// Why the server refused the location since its last check-in: it runs another SQLBuild release; absent once it checks in again.
    pub release_refusal: Option<dagnet_server::location_health::models::ReleaseRefusal>,
    pub failed_deploy: Option<FailedDeploy>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct FailedDeploy {
    pub git_revision: Option<String>,
    pub image_id: Option<String>,
    pub attempted_at: DateTime<Utc>,
    pub error: Option<String>,
    pub rules: Option<LocationRuleFailure>,
}

impl From<dagnet_server::location_health::models::FailedDeploy<DeployRules>> for FailedDeploy {
    fn from(deploy: dagnet_server::location_health::models::FailedDeploy<DeployRules>) -> Self {
        Self {
            git_revision: deploy.git_revision,
            image_id: deploy.image_id,
            attempted_at: deploy.attempted_at,
            error: deploy.error,
            rules: deploy.host.rules,
        }
    }
}

impl From<dagnet_server::problems::types::TargetHealth<crate::runs::models::SqlRunHost>>
    for PersonLocationHealth
{
    fn from(
        health: dagnet_server::problems::types::TargetHealth<crate::runs::models::SqlRunHost>,
    ) -> Self {
        Self {
            state: health.state,
            verdict: health.verdict.into(),
            warehouse_sync: health.host.warehouse_sync,
            observations: health
                .observations
                .into_iter()
                .map(LocationHealthObservation::from)
                .collect(),
            release_refusal: health.release_refusal,
            failed_deploy: health.failed_deploy.map(FailedDeploy::from),
        }
    }
}

impl From<Observation<LocationHealthReport>> for LocationHealthObservation {
    fn from(observation: Observation<LocationHealthReport>) -> Self {
        Self {
            received_at: observation.received_at,
            report: observation.report,
        }
    }
}

/// A location target's open fact, worst first: its health names the worst wherever it is shown.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum LocationFact {
    NotCheckingIn,
    /// The server has refused the location's work requests for over a minute, because it doesn't know the asking process; it clears once the target checks in.
    WorkRefused,
    /// The warehouse connection check after its last load failed.
    CantConnect,
    /// The latest deploy failed to load and no earlier version is published to run instead.
    DeployFailed,
    /// The latest deploy failed to load, so runs use the version before it.
    DeployFailedOnPrevious,
    SyncFailing,
    /// A running sync reported no progress for `SYNC_STALL_SECONDS`.
    SyncStalled,
    MissingSecrets,
    ChangePlanFailed,
    DiscoveryFailed,
    /// A running schedule's next tick is more than 30 seconds late.
    ScheduleOverdue,
    /// A trigger is skipped because its stored job or pinned snapshot can't be read, or a sensor's check failed.
    TriggerSkipped,
    /// A lifecycle event sink's newest run lost events.
    SinkFailing,
    /// The oldest finished server run waiting for the target's Recall store is halfway to the date the server deletes its log.
    RecallPruneSoon,
    /// The server deleted finished runs' logs before the target's Recall store held them.
    RecallRunsLost,
    /// Finished server runs have waited over an hour to reach the target's Recall store.
    RecallBacklog,
    /// A running calendar's dates run out within a day.
    CalendarLow,
    /// A republish dropped a calendar's pending times.
    CalendarTimesDropped,
    /// A sensor is checked again from scratch because its last check can't be read.
    SensorRechecked,
    /// A stored event of the location can't be read, so webhook delivery or a platform sensor skipped it.
    EventSkipped,
    Starting,
    /// No connection check since the version it runs was published.
    NotTested,
    Healthy,
}

impl LocationFact {
    /// The one place a problem's tier is decided: red when it stops the location's runs, amber otherwise; none when nothing is open.
    #[must_use]
    pub const fn tier(self) -> Option<ProblemTier> {
        match self {
            Self::NotCheckingIn | Self::WorkRefused | Self::CantConnect | Self::DeployFailed => {
                Some(ProblemTier::StopsRuns)
            }
            Self::DeployFailedOnPrevious
            | Self::SyncFailing
            | Self::SyncStalled
            | Self::MissingSecrets
            | Self::ChangePlanFailed
            | Self::DiscoveryFailed
            | Self::ScheduleOverdue
            | Self::TriggerSkipped
            | Self::SinkFailing
            | Self::RecallPruneSoon
            | Self::RecallRunsLost
            | Self::RecallBacklog
            | Self::CalendarLow
            | Self::CalendarTimesDropped
            | Self::SensorRechecked
            | Self::EventSkipped
            | Self::Starting
            | Self::NotTested => Some(ProblemTier::NeedsAttention),
            Self::Healthy => None,
        }
    }

    /// The tier of an open problem of this kind, which every problem the server lists carries.
    #[must_use]
    pub const fn problem_tier(self) -> ProblemTier {
        match self.tier() {
            Some(tier) => tier,
            None => ProblemTier::NeedsAttention,
        }
    }

    /// The fact a target's state is; `published` tells a failed deploy that still runs a version from one with none to run.
    #[must_use]
    pub const fn of_state(state: LocationState, published: bool) -> Self {
        match state {
            LocationState::Broken => Self::NotCheckingIn,
            LocationState::Degraded => Self::CantConnect,
            LocationState::FallingBack if published => Self::DeployFailedOnPrevious,
            LocationState::FallingBack => Self::DeployFailed,
            LocationState::MissingSecrets => Self::MissingSecrets,
            LocationState::ChangePlanFailed => Self::ChangePlanFailed,
            LocationState::DiscoveryFailed => Self::DiscoveryFailed,
            LocationState::Starting | LocationState::Publishing => Self::Starting,
            LocationState::Healthy => Self::Healthy,
        }
    }
}

impl dagnet_server::location_health::types::HealthFact for LocationFact {
    fn tier(self) -> Option<ProblemTier> {
        Self::tier(self)
    }
}

impl From<dagnet_server::location_health::models::ProblemFact> for LocationFact {
    fn from(fact: dagnet_server::location_health::models::ProblemFact) -> Self {
        use dagnet_server::location_health::models::ProblemFact;
        match fact {
            ProblemFact::NotCheckingIn => Self::NotCheckingIn,
            ProblemFact::WorkRefused => Self::WorkRefused,
            ProblemFact::ScheduleOverdue => Self::ScheduleOverdue,
            ProblemFact::TriggerSkipped => Self::TriggerSkipped,
            ProblemFact::CalendarLow => Self::CalendarLow,
            ProblemFact::CalendarTimesDropped => Self::CalendarTimesDropped,
            ProblemFact::SensorRechecked => Self::SensorRechecked,
            ProblemFact::EventSkipped => Self::EventSkipped,
            ProblemFact::Healthy => Self::Healthy,
        }
    }
}

/// A target's health verdict: its worst open fact and its tier, none when nothing is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct LocationVerdict {
    pub fact: LocationFact,
    pub tier: Option<ProblemTier>,
}

impl From<dagnet_server::location_health::models::LocationVerdict<LocationFact>>
    for LocationVerdict
{
    fn from(
        verdict: dagnet_server::location_health::models::LocationVerdict<LocationFact>,
    ) -> Self {
        Self {
            fact: verdict.fact,
            tier: verdict.tier,
        }
    }
}

/// A target's run-history sync now, as people read it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct WarehouseSyncState {
    /// A sync someone asked for that the location hasn't started, while the request lasts.
    pub requested: Option<SyncRequest>,
    /// The sync running now, from its newest report; absent when none is.
    pub running: Option<RunningSync>,
    /// The newest report is a failure.
    pub failing: bool,
    /// When the target last completed a full sync, as the server received it; null before its first since the server recorded these.
    #[schema(required = true)]
    pub completed_at: Option<DateTime<Utc>>,
}

/// When a target last reported a connection check, as the health read finds it.
#[derive(Debug, Deserialize)]
pub(crate) struct TestedAt {
    pub(crate) tested_at: Option<DateTime<Utc>>,
}

/// Who asked for a sync, and when.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SyncRequest {
    pub requested_at: DateTime<Utc>,
    pub requested_by: String,
}

/// The sync running now: when it started, when it last moved forward, and how far it has got.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RunningSync {
    pub started_at: DateTime<Utc>,
    /// The newest report, each of which moves the sync forward by a page.
    pub progressed_at: DateTime<Utc>,
    pub position: u64,
    pub kinds: u64,
    pub rows: u64,
    pub table: WarehouseHistoryKind,
    /// No progress for `SYNC_STALL_SECONDS`: a problem until it moves again, completes or fails.
    pub stalled: bool,
}

/// One target's state from its newest health observations, as the web UI shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LocationState {
    /// The newest instance has not finished its first load; it reports nothing yet, and earlier instances don't count.
    Starting,
    Healthy,
    /// The warehouse connection check after the last load failed.
    Degraded,
    /// The last load failed, so runs use the previous snapshot.
    FallingBack,
    /// The plan of what changed on the current snapshot failed, so what needs building is unknown.
    ChangePlanFailed,
    /// A provider secret is unset in the location's environment, so runs that use the provider fail.
    MissingSecrets,
    /// A discover function failed at the last publication, so its set serves its last good items or none.
    DiscoveryFailed,
    /// No instance has checked in for 90 seconds.
    Broken,
    /// The newest instance compiled its first load and is sending it to the server, then checking its connection; earlier instances keep serving.
    Publishing,
}

impl LocationState {
    /// `target`'s state at `now`: down without a recent check-in, starting until the newest instance's first load compiles, publishing until that load fails or its connection check reports, then from that instance's reports a failed load (the newest load report by arrival decides, as failed loads keep the generation they tried), missing secrets, the server's record of a failed plan of what changed, a failed discover function, then a failed connection.
    #[must_use]
    pub fn of(
        observations: &[Observation<LocationHealthReport>],
        (target, now): (&str, DateTime<Utc>),
    ) -> Self {
        let own: Vec<&Observation<LocationHealthReport>> = observations
            .iter()
            .filter(|observation| observation.report.target == target)
            .collect();
        let silence =
            chrono::TimeDelta::seconds(dagnet_server::health::constants::LOCATION_SILENCE_SECONDS);
        if !own.iter().any(|observation| {
            !matches!(observation.report.health, LocationHealth::PoolCapped { .. })
                && now - observation.received_at <= silence
        }) {
            return Self::Broken;
        }
        let change_plan_failed: bool = own.iter().any(|observation| {
            matches!(
                observation.report.health,
                LocationHealth::ChangePlanFailed { .. }
            )
        });
        let own: Vec<&Observation<LocationHealthReport>> =
            match current_instance((&own, observations.len()), (silence, now)) {
                CurrentInstance::Starting => return Self::Starting,
                CurrentInstance::Publishing => return Self::Publishing,
                CurrentInstance::Loaded(session) => own
                    .into_iter()
                    .filter(|observation| observation.report.session_id == session)
                    .collect(),
                CurrentInstance::Unknown => own,
            };
        let mut load: Option<(DateTime<Utc>, LoadReport)> = None;
        let mut secrets: Option<(DateTime<Utc>, u64)> = None;
        let mut discovery: Option<(DateTime<Utc>, bool)> = None;
        for observation in own {
            let seen = observation.received_at;
            match observation.report.health {
                LocationHealth::CompileFailed { .. } if load.is_none_or(|(at, _)| seen > at) => {
                    load = Some((seen, LoadReport::Failed));
                }
                LocationHealth::Connection { healthy, .. }
                    if load.is_none_or(|(at, _)| seen > at) =>
                {
                    load = Some((seen, LoadReport::Published { connected: healthy }));
                }
                LocationHealth::ProviderSecrets { missing, .. }
                    if secrets.is_none_or(|(at, _)| seen > at) =>
                {
                    secrets = Some((seen, missing));
                }
                LocationHealth::Discovery { ref sets, .. }
                    if discovery.is_none_or(|(at, _)| seen > at) =>
                {
                    let failing: bool = sets
                        .iter()
                        .any(|set| set.status == DiscoveredSetStatus::Failed);
                    discovery = Some((seen, failing));
                }
                _ => {}
            }
        }
        match (load.map(|(_, report)| report), secrets) {
            (Some(LoadReport::Failed), _) => Self::FallingBack,
            (_, Some((_, missing))) if missing > 0 => Self::MissingSecrets,
            _ if change_plan_failed => Self::ChangePlanFailed,
            _ if discovery.is_some_and(|(_, failing)| failing) => Self::DiscoveryFailed,
            (Some(LoadReport::Published { connected: false }), _) => Self::Degraded,
            _ => Self::Healthy,
        }
    }
}

/// How the newest load a location reported ended.
#[derive(Clone, Copy)]
enum LoadReport {
    Failed,
    Published { connected: bool },
}

/// Only named location operations cross this boundary, never arbitrary SQL or Python.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum LocationWork {
    CheckConnection {},
    /// Read SQLBuild's state and catalog back from the warehouse now, not only after a run ends.
    SyncWarehouse {},
    EvaluateSensor {
        #[schema(value_type = Object)]
        evaluation: Box<SensorEvaluationRequest>,
    },
    /// `sqb plan --json` on exact node keys the server froze from a person's build command.
    Plan {
        command: Vec<String>,
        selection: std::collections::BTreeSet<String>,
        #[schema(value_type = Object)]
        settings: std::collections::BTreeMap<String, serde_json::Value>,
        /// Plan again even when the location kept a plan for the same request.
        fresh: bool,
        /// The jobs the command names, pinned as an ad-hoc build of it pins them.
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        jobs: std::collections::BTreeMap<String, crate::runs::models::PinnedJob>,
        /// The settings the command gives, `warehouse` included though a plan never takes it; they replace the pinned jobs' own.
        #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
        given: std::collections::BTreeSet<String>,
        /// A group's members, each planned on its own as the group's run builds it, in the group's order; empty for any other build.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        members: Vec<PlanMember>,
        /// What the plan previews: a build's `sqb plan`, or what a clone or janitor would do, planned without running it.
        #[serde(
            default,
            skip_serializing_if = "crate::runs::models::RunCommand::is_build"
        )]
        previews: crate::runs::models::RunCommand,
        /// Plan a clone or janitor from the live warehouse instead of the synced copy.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        live: bool,
        /// The job run the plan previews; absent for a command's plan.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        job: Option<PlanJob>,
    },
    /// `sqb preview --json` on one model; `defer_to` overrides the target's `defer_preview_to`.
    Preview {
        model: String,
        limit: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        defer_to: Option<String>,
    },
    /// Compile and publish again, calling every discover function, as `r` does in `sqb dev`.
    Republish {
        /// The name of whoever asked, which the location prints with the request's reason.
        requested_by: String,
    },
}

/// One member of a planned group: its job, its stage in the group's order, its frozen nodes and the jobs they pin.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PlanMember {
    pub job: String,
    /// 0 for a member that waits for no other member, else one more than the latest stage it waits for.
    pub stage: u32,
    pub selection: std::collections::BTreeSet<String>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub jobs: std::collections::BTreeMap<String, crate::runs::models::PinnedJob>,
    /// The nodes the members it waits for, directly or through others, build before it, which its plan counts as built.
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub upstream: std::collections::BTreeSet<String>,
    /// The members it waits for, from the lineage between their nodes, as the group's job record lists them.
    #[serde(default)]
    pub waits_for: std::collections::BTreeSet<String>,
    /// Members upstream of it by lineage that `wait_for = { exclude }` keeps it from waiting for.
    #[serde(default)]
    pub not_waited_for: std::collections::BTreeSet<String>,
    /// Node by node, why it waits for, or reads without waiting for, each upstream member.
    #[serde(default)]
    pub reasons: Vec<dagnet_server::groups::models::WaitReason>,
    /// The earliest it starts in a run a schedule or sensor started; a plan, as a person's run, doesn't wait for it.
    #[serde(default)]
    pub not_before: Option<dagnet_server::groups::models::StartBy>,
    /// When it starts in such a run whether or not the members it waits for have ended.
    #[serde(default)]
    pub start_by: Option<dagnet_server::groups::models::StartBy>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct LocationWorkRequest {
    pub request_id: Uuid,
    pub location_id: Uuid,
    pub target: String,
    pub reason: String,
    pub work: LocationWork,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct LocationWorkClaim {
    pub request: LocationWorkRequest,
    pub generation: i64,
    pub claim_id: Uuid,
    pub session_id: Uuid,
    pub lease_expires_at: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum LocationWorkOutcome {
    Connection {
        healthy: bool,
    },
    SensorEvaluation {
        outcome: SensorFunctionOutcome,
    },
    /// The plan document `sqb plan --json` printed, or its `{"error": ...}` report.
    Plan {
        #[schema(value_type = Object)]
        document: serde_json::Value,
        /// Model diff text, which the document never carries; stored apart, never read back here.
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        diffs: std::collections::BTreeMap<String, PlanModelDiff>,
    },
    /// The document `sqb preview --json` printed: rows, unbuilt upstreams or a coded error.
    Preview {
        #[schema(value_type = Object)]
        document: serde_json::Value,
    },
    /// The location took the request; its next metadata sync reads the warehouse.
    SyncStarted {},
    /// The republish published this snapshot.
    Published {
        snapshot_id: Uuid,
        generation: i64,
    },
    /// The republish compiled nothing to publish; the last good snapshot keeps serving.
    PublishFailed {
        generation: i64,
        error: String,
    },
    Superseded {},
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct LocationWorkResult {
    pub claim_id: Uuid,
    pub session_id: Uuid,
    pub outcome: LocationWorkOutcome,
}

/// Expiry is derived from the deadline; only requests, leases and completed results are stored.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct LocationWorkRecord {
    pub request_json: LocationWorkRequest,
    pub requested_by: String,
    pub requested_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub generation: i64,
    pub result_json: Option<LocationWorkResult>,
    pub completed_at: Option<DateTime<Utc>>,
    /// While the work waits: the step its location last reported and how long ago it was requested.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<WorkProgress>,
}

/// What a `run_failed` event says: the run, what started it, when, what failed and why, with UI links.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RunFailureEvent {
    pub run_id: Uuid,
    pub run_kind: RunKind,
    pub job_key: Option<String>,
    pub location_id: Uuid,
    pub target: String,
    pub outcome: RunOutcome,
    /// The run's UI page; null when the server has no origin.
    pub url: Option<String>,
    pub trigger: RunTrigger,
    pub started_at: Option<DateTime<Utc>>,
    pub ended_at: Option<DateTime<Utc>>,
    pub duration_ms: Option<i64>,
    /// Why the run failed outside any node; null when its failed nodes or audits say why.
    pub error: Option<RunFailureCause>,
    /// The first failed nodes by key, with redacted and bounded error text.
    pub failed_nodes: Vec<RunNodeFailure>,
    pub failed_node_count: i64,
    /// The first error-severity audit failures by name.
    pub failed_audits: Vec<RunAuditFailure>,
    pub failed_audit_count: i64,
    pub succeeded_node_count: i64,
    /// The first skipped nodes by key.
    pub skipped_nodes: Vec<String>,
    pub skipped_node_count: i64,
    /// Skipped nodes whose cause another member job built; zero outside a group run.
    #[serde(default)]
    pub upstream_skipped_node_count: i64,
    /// A group run's first 20 root failures, by job and node, each with what it held back; for a blocked member, those that held it back; empty for other runs.
    #[serde(default)]
    pub root_failures: Vec<JobGroupRootFailure>,
    #[serde(default)]
    pub root_failure_count: i64,
    /// A group run's versions its members passed over as they started, each with why; empty for other runs.
    #[serde(default)]
    pub skipped_versions: Vec<dagnet_server::runs::models::SkippedVersion>,
}

/// Problems derived from live state when read; nothing here is stored.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct PlatformProblems {
    pub scheduler_leader: bool,
    /// When the last scheduler lease ran out, or will run out; absent until a server first leads.
    pub scheduler_lease_expires_at: Option<DateTime<Utc>>,
    /// The server that holds, or last held, the scheduler lease; absent until a server first leads.
    #[serde(default)]
    pub scheduler_lease_holder: Option<Uuid>,
    /// How many times a server has taken the lease; absent until a server first leads.
    #[serde(default)]
    pub scheduler_lease_epoch: Option<i64>,
    /// Servers that checked in within the last few minutes, newest first.
    #[serde(default)]
    pub servers: Vec<ServerCheckIn>,
    pub broken_locations: Vec<BrokenLocation>,
    /// Checking-in locations whose latest load, plan of what changed, discovery or connection check failed.
    #[serde(default)]
    pub failing_locations: Vec<FailingLocation>,
    /// Checking-in locations whose run-history sync is failing, until a sync report succeeds.
    #[serde(default)]
    pub failing_syncs: Vec<FailingSync>,
    /// Checking-in locations whose run-history sync reported no progress for ten minutes, until it moves, completes or fails.
    #[serde(default)]
    pub stalled_syncs: Vec<StalledSync>,
    /// Lifecycle event sinks whose newest run lost events, until a run delivers all of its events.
    #[serde(default)]
    pub failing_sinks: Vec<FailingSink>,
    /// Targets whose finished server runs have waited over an hour to reach their Recall store, until a pass copies them; each says when the oldest is deleted, and turns `recall_prune_soon` halfway there.
    #[serde(default)]
    pub recall_backlogs: Vec<RecallBacklog>,
    /// Targets with finished runs the server deleted before their Recall store held them, while the server keeps the record of each.
    #[serde(default)]
    pub recall_losses: Vec<RecallLoss>,
    /// This server's event webhooks that can't deliver, until one delivers again.
    #[serde(default)]
    pub failing_forwarding: Vec<dagnet_server::health::models::FailingForwarding>,
    pub overdue_ticks: Vec<OverdueTick>,
    /// Running calendar schedules whose dates run out within a day.
    #[serde(default)]
    pub low_calendars: Vec<LowCalendar>,
    /// Coverage and renewal outcomes visible to this reader.
    #[serde(default)]
    pub calendar_renewals: Vec<dagnet_server::problems::models::CalendarProgress>,
    /// Triggers skipped because their stored job or pinned snapshot can't be read, until their location publishes again.
    #[serde(default)]
    pub skipped_triggers: Vec<SkippedTrigger>,
    /// Calendars whose pending times a republish dropped, until their next successful tick.
    #[serde(default)]
    pub dropped_calendar_times: Vec<DroppedCalendarTimes>,
    /// Sensors checked again from scratch because their last check can't be read, until a check completes.
    #[serde(default)]
    pub rechecked_sensors: Vec<RecheckedSensor>,
    /// Stored events webhook delivery or a platform sensor skipped because this server can't read them, while they are kept and still can't be read.
    #[serde(default)]
    pub skipped_events: Vec<SkippedEvent>,
}

impl From<dagnet_server::problems::models::PlatformProblems<LocationState, SqlProblems>>
    for PlatformProblems
{
    fn from(
        problems: dagnet_server::problems::models::PlatformProblems<LocationState, SqlProblems>,
    ) -> Self {
        Self {
            scheduler_leader: problems.scheduler_leader,
            scheduler_lease_expires_at: problems.scheduler_lease_expires_at,
            scheduler_lease_holder: problems.scheduler_lease_holder,
            scheduler_lease_epoch: problems.scheduler_lease_epoch,
            servers: problems.servers,
            broken_locations: problems.broken_locations,
            failing_locations: problems
                .failing_locations
                .into_iter()
                .map(FailingLocation::from)
                .collect(),
            failing_syncs: problems.host.failing_syncs,
            stalled_syncs: problems.host.stalled_syncs,
            failing_sinks: problems.host.failing_sinks,
            recall_backlogs: problems.host.recall_backlogs,
            recall_losses: problems.host.recall_losses,
            failing_forwarding: problems.failing_forwarding,
            overdue_ticks: problems.overdue_ticks,
            low_calendars: problems.low_calendars,
            calendar_renewals: problems.calendar_renewals,
            skipped_triggers: problems.skipped_triggers,
            dropped_calendar_times: problems.dropped_calendar_times,
            rechecked_sensors: problems.rechecked_sensors,
            skipped_events: problems.skipped_events,
        }
    }
}

/// SQLBuild's own problems beside the server's: run-history syncs, lifecycle event sinks and Recall delivery.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SqlProblems {
    /// Checking-in locations whose run-history sync is failing, until a sync report succeeds.
    #[serde(default)]
    pub failing_syncs: Vec<FailingSync>,
    /// Checking-in locations whose run-history sync reported no progress for ten minutes, until it moves, completes or fails.
    #[serde(default)]
    pub stalled_syncs: Vec<StalledSync>,
    /// Lifecycle event sinks whose newest run lost events, until a run delivers all of its events.
    #[serde(default)]
    pub failing_sinks: Vec<FailingSink>,
    /// Targets whose finished server runs have waited over an hour to reach their Recall store, until a pass copies them.
    #[serde(default)]
    pub recall_backlogs: Vec<RecallBacklog>,
    /// Targets with finished runs the server deleted before their Recall store held them.
    #[serde(default)]
    pub recall_losses: Vec<RecallLoss>,
}

/// What SQLBuild shows of one target beside its state: its run-history sync.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SqlTargetHealth {
    pub warehouse_sync: WarehouseSyncState,
}

/// What a failed deploy carries beside the server's fields: the rules' findings that failed the load.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct DeployRules {
    pub rules: Option<LocationRuleFailure>,
}

impl From<dagnet_server::problems::models::FailingLocation<LocationState>> for FailingLocation {
    fn from(location: dagnet_server::problems::models::FailingLocation<LocationState>) -> Self {
        Self {
            location_id: location.location_id,
            location_name: location.location_name,
            target: location.target,
            state: location.state,
            failed_at: location.failed_at,
            error: location.error,
            serving: location.serving,
            tier: location.tier,
        }
    }
}

/// A checking-in location whose latest load, plan of what changed, discovery or connection check failed, and what it serves instead.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct FailingLocation {
    pub location_id: Uuid,
    pub location_name: String,
    pub target: String,
    /// `falling_back`, `change_plan_failed`, `discovery_failed` or `degraded`.
    pub state: LocationState,
    /// When the failure was reported.
    pub failed_at: DateTime<Utc>,
    /// What failed, redacted; absent when an older location reported no text.
    pub error: Option<String>,
    /// The snapshot the target serves; absent before its first publication.
    pub serving: Option<SnapshotRecord>,
    /// Whether the failure stops runs, by `LocationFact::tier` of `state`.
    pub tier: ProblemTier,
}

/// A checking-in location whose run-history sync reported no progress for `SYNC_STALL_SECONDS`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct StalledSync {
    pub location_id: Uuid,
    pub location_name: String,
    pub target: String,
    /// The last progress report.
    pub progressed_at: DateTime<Utc>,
    pub position: u64,
    pub kinds: u64,
    pub table: WarehouseHistoryKind,
    /// Always `needs_attention`, by `LocationFact::tier`.
    pub tier: ProblemTier,
}

/// A checking-in location whose run-history sync is failing: since when, why, and when it tries again.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct FailingSync {
    pub location_id: Uuid,
    pub location_name: String,
    pub target: String,
    /// The first failure in a row.
    pub since: DateTime<Utc>,
    /// What failed, redacted.
    pub reason: String,
    /// The location couldn't reach the warehouse, so no compute ran.
    pub unreachable: bool,
    /// Failed reads stopped the sync; it resumes on request, after the next run or a publish.
    pub halted: bool,
    /// When the location tries again, and how many seconds it waits between tries.
    pub retry_at: Option<DateTime<Utc>>,
    pub retry_seconds: Option<u64>,
    /// The newest report of a sync that worked.
    pub last_success_at: Option<DateTime<Utc>>,
    /// Always `needs_attention`, by `LocationFact::tier`.
    pub tier: ProblemTier,
}

/// A lifecycle event sink whose runs lose events: since its first lossy run in a row, and why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct FailingSink {
    pub location_id: Uuid,
    pub location_name: String,
    pub target: String,
    /// The sink's name in the project.
    pub sink: String,
    /// The first run in a row whose events it lost.
    pub since: DateTime<Utc>,
    /// What it lost, such as `8 of 8 events not delivered (8 failed)`.
    pub reason: String,
    /// The newest run whose events it lost; `None` when the location's own interpreter lost them.
    pub run_id: Option<Uuid>,
    /// The newest run before that whose events it all delivered.
    pub last_success_at: Option<DateTime<Utc>>,
    /// Always `needs_attention`, by `LocationFact::problem_tier`.
    pub tier: ProblemTier,
}

/// A target whose Recall delivery needs attention: its finished server runs have waited too long for its store, or its location's passes keep failing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RecallBacklog {
    pub location_id: Uuid,
    pub location_name: String,
    pub target: String,
    /// Run invocations the store lacked when a pass last counted them; absent when no pass in the last day counted.
    pub missing: Option<u64>,
    /// When the oldest of those runs ended; the server deletes its log `run_log_days` after. Absent when none waited.
    pub oldest_missing_at: Option<DateTime<Utc>>,
    /// No pass has succeeded since then: the newest successful pass, or the first report of the last day when none succeeded. Absent when the newest pass succeeded.
    pub failing_since: Option<DateTime<Utc>>,
    /// Why the newest pass stopped, redacted; absent when it finished but runs still wait.
    pub error: Option<String>,
    /// When the location reported the pass.
    pub reported_at: DateTime<Utc>,
    /// When the server deletes the oldest waiting run's log, `run_log_days` after it ended; absent when none waited.
    pub prunes_at: Option<DateTime<Utc>>,
    /// `recall_prune_soon` once the oldest waiting run is halfway to `prunes_at`, else `recall_backlog`.
    pub fact: LocationFact,
    /// Always `needs_attention`, by `LocationFact::problem_tier`.
    pub tier: ProblemTier,
}

/// A target's finished runs the server deleted before its Recall store held them, counted from the record of each kept by the server.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RecallLoss {
    pub location_id: Uuid,
    pub location_name: String,
    pub target: String,
    /// How many runs were lost.
    pub runs: u64,
    /// When the newest of them ended.
    pub latest_ended_at: DateTime<Utc>,
    /// Always `needs_attention`, by `LocationFact::problem_tier`.
    pub tier: ProblemTier,
}

/// A run's report of its sinks' deliveries, with where the run ran.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SinkReport {
    pub(crate) location_id: Uuid,
    pub(crate) location_name: String,
    pub(crate) target: String,
    pub(crate) run_id: Option<Uuid>,
    pub(crate) at: DateTime<Utc>,
    pub(crate) sinks: Vec<crate::runs::models::SinkDelivery>,
    pub(crate) teardown_failures: Vec<String>,
}

/// A stored sink delivery report and where its run ran.
#[derive(Debug, Deserialize)]
pub(crate) struct SinkReportRow {
    pub(crate) occurred_at: DateTime<Utc>,
    pub(crate) payload: SinkReportPayload,
    pub(crate) location_id: Uuid,
    pub(crate) location_name: String,
    pub(crate) target: String,
}

/// A finished run's claim whose run process log retention deletes, with the run and whether its target copies Recall to a store of its own (1) or not (0).
#[derive(Debug, Deserialize)]
pub(crate) struct ExpiredClaim {
    pub(crate) claim: String,
    pub(crate) run_id: Uuid,
    pub(crate) location_id: Uuid,
    pub(crate) target: String,
    pub(crate) job_key: Option<String>,
    pub(crate) ended_at: DateTime<Utc>,
    pub(crate) delivering: i64,
}

/// A location's stored sink delivery report and its location.
#[derive(Debug, Deserialize)]
pub(crate) struct LocationSinkRow {
    pub(crate) occurred_at: DateTime<Utc>,
    pub(crate) payload: LocationSinkPayload,
}

/// A stored location health event's payload.
#[derive(Debug, Deserialize)]
pub(crate) struct LocationSinkPayload {
    pub(crate) location_id: Uuid,
    pub(crate) report: LocationHealthReport,
}

/// A location interpreter's reply to `sink_deliveries`: each sink's totals since the interpreter started.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SinkDeliveryTotals {
    pub sinks: Vec<crate::runs::models::SinkDelivery>,
}

/// A stored run change's payload.
#[derive(Debug, Deserialize)]
pub(crate) struct SinkReportPayload {
    pub(crate) change: crate::runs::models::RunChangeRequest,
}

/// A sink's reports read newest first: failing so far, failing before a lossless report, or never failing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SinkStreak {
    Failing(FailingSink),
    Ended(FailingSink),
    Clear,
}

/// When a location checks its warehouse connection on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionCheckTrigger {
    /// The first check after the location process starts and publishes.
    Startup,
    /// After the location published a later snapshot.
    Publish,
}

/// How far one synchronization has got, so people see it running and when it completed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WarehouseSyncProgress {
    /// The reported kind's position in the synchronization, from 1.
    pub position: u64,
    /// Kinds the synchronization reads: 14 for each state schema.
    pub kinds: u64,
    /// Rows the synchronization has delivered, this report's included.
    pub rows: u64,
    /// Milliseconds since the synchronization began.
    pub elapsed_millis: u64,
    /// This report's page was the synchronization's last, so it has completed.
    pub completed: bool,
    /// Failed reads in a row stopped the sync until a run, a request, a publication or `next_sync_at`.
    #[serde(default)]
    pub halted: bool,
}

/// What went wrong reading one page, without the warehouse's message, which may name hosts or users.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum WarehouseReadFailure {
    /// The reader did not start, or the read raised an error after connecting.
    ReadError {},
    /// The reader could not reach the warehouse, so no compute ran; these never stop the sync.
    Unreachable {},
    /// The reader did not answer within this many seconds.
    TimedOut { seconds: u64 },
}

/// Configured rules that failed a location's load: how many findings, and the first of them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct LocationRuleFailure {
    pub finding_count: u64,
    /// At most `MAX_REPORTED_RULE_FINDINGS`, in the rules' order.
    pub findings: Vec<LocationRuleFinding>,
}

/// One rule finding as `sqb compile` prints it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct LocationRuleFinding {
    pub code: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u64>,
}

use dagnet_server::platform::models::SnapshotRecord;
