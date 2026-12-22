use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum PlatformEventKind {
    Heartbeat,
    SchedulerNoLeader,
    TickOverdue,
    CalendarHorizonLow,
    LocationBroken,
    LocationFailing,
    LaunchFailed,
    RunFailed,
    /// A group member ended blocked; only `platform_event` sensors that list it receive it, never webhooks.
    RunBlocked,
    TriggerSkipped,
    SensorRechecked,
    CalendarTimesDropped,
    UnreadableEventSkipped,
    ControlSessionCutOff,
    RecallRunLost,
    RecallPruneSoon,
    VersionSkipped,
}

impl PlatformEventKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Heartbeat => "heartbeat",
            Self::SchedulerNoLeader => "scheduler_no_leader",
            Self::TickOverdue => "tick_overdue",
            Self::CalendarHorizonLow => "calendar_horizon_low",
            Self::LocationBroken => "location_broken",
            Self::LocationFailing => "location_failing",
            Self::LaunchFailed => "launch_failed",
            Self::RunFailed => "run_failed",
            Self::RunBlocked => "run_blocked",
            Self::TriggerSkipped => "trigger_skipped",
            Self::SensorRechecked => "sensor_rechecked",
            Self::CalendarTimesDropped => "calendar_times_dropped",
            Self::UnreadableEventSkipped => "unreadable_event_skipped",
            Self::ControlSessionCutOff => "control_session_cut_off",
            Self::RecallRunLost => "recall_run_lost",
            Self::RecallPruneSoon => "recall_prune_soon",
            Self::VersionSkipped => "version_skipped",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PlatformEvent<State, Failure> {
    Heartbeat {
        /// This server's ID, which it also holds the scheduler lease under.
        replica_id: Uuid,
        /// The control store's database size on disk when the replica checked in.
        store_bytes: i64,
        /// Whether this server runs a scheduler; absent from servers that predate it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        scheduler: Option<bool>,
        /// The server's software version; absent from servers that predate it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        version: Option<String>,
    },
    SchedulerNoLeader,
    TickOverdue {
        trigger_id: Uuid,
        scheduled_for: DateTime<Utc>,
    },
    CalendarHorizonLow {
        trigger_id: Uuid,
        refresh_at: DateTime<Utc>,
        horizon_end: Option<DateTime<Utc>>,
    },
    /// All observed instances of this location/target have missed three heartbeats.
    LocationBroken {
        location_id: Uuid,
        target: String,
        last_seen_at: DateTime<Utc>,
    },
    /// A checking-in location's latest load, plan of what changed, discovery or connection check failed; `serving_generation` is what runs use instead.
    LocationFailing {
        location_id: Uuid,
        target: String,
        state: State,
        failed_at: DateTime<Utc>,
        error: Option<String>,
        serving_generation: Option<i64>,
    },
    /// A launch attempt or its response failed; the worker may still start or finish.
    LaunchFailed {
        run_id: Uuid,
        claim_id: Uuid,
        code: String,
    },
    /// A job, group or ad-hoc run ended failed; only the webhook and platform sensors receive it, never person reads.
    RunFailed(Box<Failure>),
    /// A group member ended blocked: nothing of its own failed, and nodes were skipped because another member's failed; `root_failures` names those. Only `platform_event` sensors that list it receive it, never webhooks.
    RunBlocked(Box<Failure>),
    /// A trigger was skipped because its stored job or pinned snapshot can't be read, or a sensor because its check failed; `reason` says which.
    TriggerSkipped {
        trigger_id: Uuid,
        snapshot_id: Uuid,
        reason: String,
    },
    /// A sensor's last check was recorded by an earlier release in a form that can't be read, so evaluation `evaluation_id` checked it again from scratch; withdrawn once a check completes.
    SensorRechecked {
        trigger_id: Uuid,
        snapshot_id: Uuid,
        evaluation_id: Uuid,
    },
    /// A republish dropped a calendar's pending past-due `times`, because its previous definition, published by an earlier release, can't be read; withdrawn at the trigger's next successful tick.
    CalendarTimesDropped {
        trigger_id: Uuid,
        snapshot_id: Uuid,
        times: Vec<DateTime<Utc>>,
    },
    /// Webhook delivery or a platform sensor skipped stored event `storage_id`, which this server can't read, and carried on; listed as a problem while the event is kept and still can't be read.
    UnreadableEventSkipped {
        storage_id: i64,
        event_id: Uuid,
        /// The stored type, such as `platform_run_failed`.
        event_type: String,
        /// The location target the event concerns, when it names or leads to one.
        location_id: Option<Uuid>,
        target: Option<String>,
        /// Why the event couldn't be read.
        reason: String,
    },
    /// The control database cut off one of this server's sessions: a statement ran past its limit, or a transaction sat idle past its own, and was rolled back.
    ControlSessionCutOff {
        /// The transaction sat idle past its limit, rather than a statement running past its own.
        idle: bool,
        cut_at: DateTime<Utc>,
        error: String,
    },
    /// Retention deleted a finished run's log before the target's Recall store held it, so the store will never have that run. Recorded once per run.
    RecallRunLost {
        location_id: Uuid,
        target: String,
        run_id: Uuid,
        job_key: Option<String>,
        ended_at: DateTime<Utc>,
    },
    /// The oldest finished run waiting for the target's Recall store is halfway to the date the server deletes its log. Recorded once per outage: runs already waiting when it was recorded don't record it again.
    RecallPruneSoon {
        location_id: Uuid,
        target: String,
        /// Run invocations the store lacked when a pass last counted them.
        missing: Option<u64>,
        oldest_missing_at: DateTime<Utc>,
        prunes_at: DateTime<Utc>,
    },
    /// A member of a group run started on an older version than one published since, because that version can't serve it, so a fix it carries is not in this run. Recorded once per job and skipped version in a group run, as the member starts.
    VersionSkipped {
        location_id: Uuid,
        target: String,
        /// Stored events written before the rename say `group_run_id`, which still reads.
        #[serde(alias = "group_run_id")]
        job_group_run_id: Uuid,
        /// The member's run that first passed over the version.
        run_id: Uuid,
        job_key: String,
        /// The version passed over, and the version the member started on.
        skipped_generation: i64,
        started_generation: i64,
        /// Why: `group_removed`, `member_removed`, `selection_removed`, `writes_more`, `rewrites_history`, `database_file_changed` or `unreadable`.
        reason_code: String,
        /// The reason as one plain sentence, such as `makes marts_job also write udf:order_bonus`.
        message: String,
    },
}

impl<State, Failure> PlatformEvent<State, Failure> {
    #[must_use]
    pub const fn kind(&self) -> PlatformEventKind {
        match self {
            Self::Heartbeat { .. } => PlatformEventKind::Heartbeat,
            Self::SchedulerNoLeader => PlatformEventKind::SchedulerNoLeader,
            Self::TickOverdue { .. } => PlatformEventKind::TickOverdue,
            Self::CalendarHorizonLow { .. } => PlatformEventKind::CalendarHorizonLow,
            Self::LocationBroken { .. } => PlatformEventKind::LocationBroken,
            Self::LocationFailing { .. } => PlatformEventKind::LocationFailing,
            Self::LaunchFailed { .. } => PlatformEventKind::LaunchFailed,
            Self::RunFailed(_) => PlatformEventKind::RunFailed,
            Self::RunBlocked(_) => PlatformEventKind::RunBlocked,
            Self::TriggerSkipped { .. } => PlatformEventKind::TriggerSkipped,
            Self::SensorRechecked { .. } => PlatformEventKind::SensorRechecked,
            Self::CalendarTimesDropped { .. } => PlatformEventKind::CalendarTimesDropped,
            Self::UnreadableEventSkipped { .. } => PlatformEventKind::UnreadableEventSkipped,
            Self::ControlSessionCutOff { .. } => PlatformEventKind::ControlSessionCutOff,
            Self::RecallRunLost { .. } => PlatformEventKind::RecallRunLost,
            Self::RecallPruneSoon { .. } => PlatformEventKind::RecallPruneSoon,
            Self::VersionSkipped { .. } => PlatformEventKind::VersionSkipped,
        }
    }

    #[must_use]
    pub const fn event_type(&self) -> &'static str {
        match self {
            Self::Heartbeat { .. } => "platform_heartbeat",
            Self::SchedulerNoLeader => "platform_scheduler_no_leader",
            Self::TickOverdue { .. } => "platform_tick_overdue",
            Self::CalendarHorizonLow { .. } => "platform_calendar_horizon_low",
            Self::LocationBroken { .. } => "platform_location_broken",
            Self::LocationFailing { .. } => "platform_location_failing",
            Self::LaunchFailed { .. } => "platform_launch_failed",
            Self::RunFailed(_) => "platform_run_failed",
            Self::RunBlocked(_) => "platform_run_blocked",
            Self::TriggerSkipped { .. } => "platform_trigger_skipped",
            Self::SensorRechecked { .. } => "platform_sensor_rechecked",
            Self::CalendarTimesDropped { .. } => "platform_calendar_times_dropped",
            Self::UnreadableEventSkipped { .. } => "platform_unreadable_event_skipped",
            Self::ControlSessionCutOff { .. } => "platform_control_session_cut_off",
            Self::RecallRunLost { .. } => "platform_recall_run_lost",
            Self::RecallPruneSoon { .. } => "platform_recall_prune_soon",
            Self::VersionSkipped { .. } => "platform_version_skipped",
        }
    }
}

/// A stored platform event a person may see; the location target is absent for server-wide events.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct PersonPlatformEvent<E> {
    pub storage_id: i64,
    pub event_id: Uuid,
    pub occurred_at: DateTime<Utc>,
    pub event: E,
    pub location_id: Option<Uuid>,
    pub target: Option<String>,
}

/// One scan of stored platform events, keeping those the person may see.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct PersonPlatformEventPage<E> {
    pub events: Vec<E>,
    /// The `before` that continues the scan, absent once no older events remain; a page can be empty and still continue.
    pub before: Option<i64>,
    /// Stored events of this scan that this server can't read, such as a kind or shape from another release; each is listed, never dropped.
    #[serde(default)]
    pub unreadable: Vec<UnreadablePlatformEvent>,
}

/// A stored platform event this server can't read: what is known about it and why reading it failed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct UnreadablePlatformEvent {
    pub storage_id: i64,
    pub event_id: Uuid,
    pub occurred_at: DateTime<Utc>,
    /// The stored type, such as `platform_location_failing`.
    pub event_type: String,
    /// Why the event couldn't be read.
    pub error: String,
    /// The location target the event names, when it names one that can be read.
    pub location_id: Option<Uuid>,
    pub target: Option<String>,
}

/// The location target, trigger or run an unreadable event's payload names, each absent when it can't be read.
#[derive(Debug, Default, Deserialize)]
pub(crate) struct PayloadScope {
    #[serde(default)]
    pub(crate) location_id: Option<Uuid>,
    #[serde(default)]
    pub(crate) target: Option<String>,
    #[serde(default)]
    pub(crate) trigger_id: Option<Uuid>,
    #[serde(default)]
    pub(crate) run_id: Option<Uuid>,
}

/// An unreadable stored event and the trigger or run its payload names, whose location target scopes it.
#[derive(Debug)]
pub struct UnreadableRow {
    pub event: UnreadablePlatformEvent,
    pub scope: Option<Uuid>,
}

/// A stored platform event row with its payload not yet read, so one row that can't be read never fails the rest.
#[derive(Debug, Deserialize)]
pub struct StoredPlatformEvent {
    pub storage_id: i64,
    pub(crate) event_id: Uuid,
    pub(crate) occurred_at: DateTime<Utc>,
    pub(crate) event_type: String,
    pub(crate) payload: serde_json::Value,
}

/// The location target a trigger or run belongs to.
#[derive(Debug, Deserialize)]
pub(crate) struct EventScope {
    pub(crate) id: Uuid,
    pub(crate) location_id: Uuid,
    pub(crate) target: String,
}

/// Stable event identity permits receiver-side deduplication after uncertain acknowledgements.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlatformEventEnvelope<E> {
    pub storage_id: i64,
    pub event_id: Uuid,
    pub occurred_at: DateTime<Utc>,
    pub payload: PlatformEventPayload<E>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlatformEventPayload<E> {
    pub platform: E,
}

/// A server as its newest heartbeat describes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ServerCheckIn {
    /// The ID it checks in and holds the scheduler lease under.
    pub server_id: Uuid,
    pub last_seen_at: DateTime<Utc>,
    /// Whether it runs a scheduler; absent for servers that predate reporting it.
    #[serde(default)]
    pub scheduler: Option<bool>,
    /// Its software version; absent for servers that predate reporting it.
    #[serde(default)]
    pub version: Option<String>,
}

/// A control-plane fact for the host to sequence and append.
#[derive(Debug)]
pub struct ControlEvent<'a> {
    pub event_id: Uuid,
    pub invocation_id: String,
    pub event_type: &'a str,
    pub producer: &'static str,
    pub occurred_at: DateTime<Utc>,
    pub run_id: Option<Uuid>,
    pub payload: serde_json::Value,
}
