//! Resolved, serializable declarations; Python objects never enter scheduler state.

use std::collections::{BTreeMap, BTreeSet};

use crate::declarations::types::JobGroupDefinition;
use chrono::{DateTime, Utc};
use dagnet_server::groups::models::JobMember;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::runs::models::{RunCommand, RunWork};
use crate::sensors::models::SensorDefinition;
use crate::snapshots::constants::UNREADABLE_WORDING;

use dagnet_store::store::errors::ControlError;

use crate::declarations::types::JobDefinition;
use dagnet_server::declarations::models::{
    DeclarationSource, DeclaredAt, OnFailure, Overlap, PoolUse, ResolvedConcurrency,
    TriggerDefinition,
};
use dagnet_server::scheduler::models::TriggerStatus;
/// What a job does: build its selection, clone it from another target, or clean up its target.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobWork {
    #[default]
    Build,
    /// Copies the selection's relations, views and functions from `from` into the run's target.
    Clone {
        from: String,
        /// Copies data even where the warehouse could clone without copying.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        hard_copy: bool,
        /// The most relations a run copies at once; unset leaves it to the target and project.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        concurrency: Option<u32>,
    },
    /// Archives and drops what the target no longer builds and prunes its state history; it has no selection.
    Janitor(JanitorOptions),
}

impl JobWork {
    /// The command settings a run of the job executes with: a build job's own settings, or a clone or janitor job's flags.
    #[must_use]
    pub fn run_settings(
        &self,
        settings: &BTreeMap<String, serde_json::Value>,
    ) -> BTreeMap<String, serde_json::Value> {
        if self.is_build() {
            settings.clone()
        } else {
            self.settings()
        }
    }

    /// Why the job's settings or retry don't fit what it does; `None` for every build job.
    #[must_use]
    pub fn work_refusal(&self, job: &JobDefinition) -> Option<String> {
        if !self.is_build() && !job.settings.is_empty() {
            return Some(format!(
                "is a {} job and takes no build settings",
                self.command().as_str()
            ));
        }
        if matches!(self, JobWork::Janitor(_)) && job.on_failure.is_some() {
            return Some("is a janitor job and has no nodes to retry".into());
        }
        None
    }
}

impl JobWork {
    #[must_use]
    pub fn is_build(&self) -> bool {
        *self == Self::Build
    }

    /// The `sqb` command a run of the job executes.
    #[must_use]
    pub const fn command(&self) -> RunCommand {
        match self {
            Self::Build => RunCommand::Build,
            Self::Clone { .. } => RunCommand::Clone,
            Self::Janitor(_) => RunCommand::Janitor,
        }
    }

    /// What a run of the job does, as a run reports it: its command and, for a clone, the target it copies from.
    #[must_use]
    pub fn run_work(&self) -> RunWork {
        RunWork {
            command: self.command(),
            clone_from: match self {
                Self::Clone { from, .. } => Some(from.clone()),
                Self::Build | Self::Janitor(_) => None,
            },
        }
    }

    /// The command's flags a run freezes, by flag name; a build job's come from its settings instead.
    #[must_use]
    pub fn settings(&self) -> BTreeMap<String, serde_json::Value> {
        let mut settings: BTreeMap<String, serde_json::Value> = BTreeMap::new();
        match self {
            Self::Build => {}
            Self::Clone {
                from,
                hard_copy,
                concurrency,
            } => {
                settings.insert("from_target".into(), serde_json::json!(from));
                if *hard_copy {
                    settings.insert("hard_copy".into(), serde_json::json!(true));
                }
                if let Some(limit) = concurrency {
                    settings.insert("concurrency".into(), serde_json::json!(limit));
                }
            }
            Self::Janitor(options) => {
                settings.insert("auto_approve".into(), serde_json::json!(true));
                if let Some(days) = options.retention_days {
                    settings.insert("retention_days".into(), serde_json::json!(days));
                }
                if let Some(versions) = options.direct_state_history_versions {
                    settings.insert(
                        "direct_state_history_versions".into(),
                        serde_json::json!(versions),
                    );
                }
                if options.keep_in_use == Some(true) {
                    settings.insert("keep_in_use".into(), serde_json::json!(true));
                }
            }
        }
        settings
    }
}

/// A janitor job's overrides of the project's `janitor` settings; each unset one keeps the project's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JanitorOptions {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retention_days: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direct_state_history_versions: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep_in_use: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Definitions {
    pub jobs: BTreeMap<String, JobDefinition>,
    pub groups: BTreeMap<String, JobGroupDefinition>,
    pub triggers: BTreeMap<String, TriggerDefinition>,
    pub sensors: BTreeMap<String, SensorDefinition>,
    pub roles: Option<serde_json::Value>,
}

impl Definitions {
    /// A malformed declaration fails just the work pinned to that snapshot.
    pub(crate) fn frozen(
        snapshot_id: Uuid,
        documents: &BTreeMap<String, serde_json::Value>,
    ) -> Result<Self, ControlError> {
        crate::declarations::_helpers::documents::decode_definitions(documents).map_err(|detail| {
            ControlError::UnreadableSnapshot {
                snapshot_id,
                run_id: None,
                detail,
                wording: UNREADABLE_WORDING,
            }
        })
    }
}

/// Legacy schedule documents retain their stored shape; sensors add a distinct condition shape.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(untagged)]
pub enum TriggerDeclaration {
    Schedule(TriggerDefinition),
    Sensor(SensorDefinition),
}

/// A job or group of the current published snapshot. Settings are left out of person reads.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct JobRecord {
    pub job_key: String,
    /// `job` or `group`; a group's selection is the union of its member jobs' selections.
    pub kind: dagnet_server::runs::models::RunKind,
    pub description: String,
    pub selection: BTreeSet<String>,
    /// Each pool the job takes, by pool name.
    pub pools: Vec<PoolUse>,
    /// The job's own `concurrency` setting, models building at once in a run; absent uses the project's.
    pub concurrency: Option<u64>,
    /// The job's own `ignore_audit_failures` setting; absent uses the target's, then the project's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ignore_audit_failures: Option<bool>,
    /// The most of the job's nodes a run builds at once on the snapshot's target; absent for older snapshots.
    pub resolved_concurrency: Option<ResolvedConcurrency>,
    pub snapshot_id: uuid::Uuid,
    /// A job's selectors as written; absent for a group and for snapshots published before they were recorded.
    pub select: Option<String>,
    pub declared_at: Option<DeclaredAt>,
    pub owner: Option<String>,
    pub overlap: Overlap,
    pub on_failure: Option<OnFailure>,
    /// What a run of the job does: build, clone from another target, or clean up; a group's members do the work, so a group builds.
    pub work: RunWork,
}

/// A `sqb_jobs` row's snapshot and declaration as stored.
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct StoredJob {
    pub snapshot_id: uuid::Uuid,
    pub definition_json: JobDefinition,
}

/// One job or group as declared, for a person who may list the target; free-form setting values are withheld.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct JobDetailRecord {
    pub job_key: String,
    pub kind: dagnet_server::runs::models::RunKind,
    pub description: String,
    pub snapshot_id: uuid::Uuid,
    pub selection: BTreeSet<String>,
    /// Each pool the job takes, by pool name.
    pub pools: Vec<PoolUse>,
    /// The job's own `concurrency` setting, models building at once in a run; absent uses the project's.
    pub concurrency: Option<u64>,
    /// The job's own `ignore_audit_failures` setting; absent uses the target's, then the project's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ignore_audit_failures: Option<bool>,
    /// The most of the job's nodes a run builds at once on the snapshot's target; absent for older snapshots.
    pub resolved_concurrency: Option<ResolvedConcurrency>,
    /// Command settings other than `vars`, which `variables` shows; a `defer_*` value that is not a target name shows as `[REDACTED]`, and text values pass through secret redaction.
    pub settings: BTreeMap<String, serde_json::Value>,
    /// The variables a run of the job sets, by name.
    pub variables: Vec<ShownVariable>,
    /// A group's member jobs in run order; empty for a job.
    pub members: Vec<JobMember>,
    /// The groups this job belongs to.
    pub member_of: BTreeSet<String>,
    pub select: Option<String>,
    pub exclude: Option<String>,
    /// Empty when the declaration applies to every target.
    pub targets: BTreeSet<String>,
    pub declared_at: Option<DeclaredAt>,
    /// The job's or group's file as published; absent for snapshots published without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub declaration: Option<DeclarationSource>,
    /// The cursor type every selected cursor node shares; absent when none has a cursor or types differ.
    pub cursor_type: Option<String>,
    pub owner: Option<String>,
    pub overlap: Overlap,
    /// Also applies to the job inside a group run: the group retries it while the members that depend on it wait.
    pub on_failure: Option<OnFailure>,
    /// What a run of the job does, as on `JobRecord`.
    pub work: RunWork,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct TriggerRecord {
    pub trigger_id: uuid::Uuid,
    pub name: String,
    /// The job or group a schedule starts; `None` for a sensor, whose function chooses.
    pub job_key: Option<String>,
    pub definition_json: TriggerDeclaration,
    pub status: TriggerStatus,
    pub last_tick_for: Option<DateTime<Utc>>,
    pub next_due_at: Option<DateTime<Utc>>,
}

/// A trigger as people list it, with its newest tick so a list needs no read per trigger.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct PersonTriggerRecord {
    #[serde(flatten)]
    pub trigger: TriggerRecord,
    /// A schedule's newest tick.
    pub latest_tick: Option<dagnet_control::scheduler::models::TickRecord>,
    /// A sensor's newest tick, as its own history lists it first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_sensor_tick: Option<dagnet_server::sensors::models::PersonSensorEvaluation>,
    /// A running schedule's next due times from `next_due_at` on, at most five; empty otherwise.
    pub upcoming: Vec<DateTime<Utc>>,
    /// A sensor whose latest ticks failed: since when and the event it is stuck on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sensor_failing: Option<dagnet_server::sensors::models::SensorFailing>,
    /// The trigger's source in the current snapshot; absent for snapshots published without it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub declaration: Option<DeclarationSource>,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct EditableTriggerState {
    pub(crate) definition_json: TriggerDeclaration,
    pub(crate) name: String,
    pub(crate) location_id: uuid::Uuid,
    pub(crate) target: String,
    pub(crate) snapshot_id: uuid::Uuid,
    pub(crate) started_at: DateTime<Utc>,
    pub(crate) last_tick_for: Option<DateTime<Utc>>,
    pub(crate) status_override: Option<TriggerStatus>,
}

/// A schedule's state before a republish: its timing columns, which always read, and its definition, `None` when an earlier release stored it in a form that no longer decodes.
#[derive(Clone, Debug)]
pub(crate) struct PreviousTriggerState {
    pub(crate) definition_json: Option<TriggerDefinition>,
    pub(crate) started_at: DateTime<Utc>,
    pub(crate) last_tick_for: Option<DateTime<Utc>>,
    pub(crate) status_override: Option<TriggerStatus>,
}

/// A schedule's stored state as read before a republish, with its definition still undecoded.
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct StoredTriggerState {
    pub(crate) trigger_id: Uuid,
    pub(crate) definition_json: serde_json::Value,
    pub(crate) started_at: DateTime<Utc>,
    pub(crate) last_tick_for: Option<DateTime<Utc>>,
    pub(crate) status_override: Option<TriggerStatus>,
}

/// Only the calendar times of a stored definition, read leniently to report which a republish drops when the rest no longer decodes.
#[derive(Clone, Debug, Default, Deserialize)]
pub(crate) struct StoredCalendarTimes {
    #[serde(default)]
    pub(crate) schedule: StoredSchedule,
}

/// A stored schedule's calendar times; any other kind has none.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum StoredSchedule {
    Calendar {
        #[serde(default)]
        times: Vec<DateTime<Utc>>,
    },
    #[default]
    #[serde(other)]
    Other,
}

/// Snapshots' declarations as read together, each taken by its snapshot.
#[derive(Debug, Default)]
pub(crate) struct FrozenDefinitions {
    pub(crate) by_snapshot: BTreeMap<Uuid, Result<Definitions, ControlError>>,
}

impl FrozenDefinitions {
    /// The declarations of `snapshot_id`; a snapshot that was not read is unreadable like one that no longer decodes.
    pub(crate) fn take(&mut self, snapshot_id: Uuid) -> Result<Definitions, ControlError> {
        self.by_snapshot.remove(&snapshot_id).unwrap_or_else(|| {
            Err(ControlError::UnreadableSnapshot {
                snapshot_id,
                run_id: None,
                detail: "its declarations were not read".into(),
                wording: UNREADABLE_WORDING,
            })
        })
    }
}

/// A variable a run, a dry run or a job sets: its name for every reader, its value only for one who holds view.sql on every current node of the target.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ShownVariable {
    pub name: String,
    /// Absent for a reader without view.sql on every current node of the target.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<serde_json::Value>,
}

impl From<dagnet_server::declarations::models::JobRecord<RunWork>> for JobRecord {
    fn from(job: dagnet_server::declarations::models::JobRecord<RunWork>) -> Self {
        JobRecord {
            job_key: job.job_key,
            kind: job.kind,
            description: job.description,
            selection: job.selection,
            pools: job.pools,
            concurrency: job.concurrency,
            ignore_audit_failures: job.ignore_audit_failures,
            resolved_concurrency: job.resolved_concurrency,
            snapshot_id: job.snapshot_id,
            select: job.select,
            declared_at: job.declared_at,
            owner: job.owner,
            overlap: job.overlap,
            on_failure: job.on_failure,
            work: job.work,
        }
    }
}

impl From<dagnet_server::declarations::models::JobDetailRecord<RunWork, Vec<ShownVariable>>>
    for JobDetailRecord
{
    fn from(
        job: dagnet_server::declarations::models::JobDetailRecord<RunWork, Vec<ShownVariable>>,
    ) -> Self {
        JobDetailRecord {
            job_key: job.job_key,
            kind: job.kind,
            description: job.description,
            snapshot_id: job.snapshot_id,
            selection: job.selection,
            pools: job.pools,
            concurrency: job.concurrency,
            ignore_audit_failures: job.ignore_audit_failures,
            resolved_concurrency: job.resolved_concurrency,
            settings: job.settings,
            variables: job.variables,
            members: job.members,
            member_of: job.member_of,
            select: job.select,
            exclude: job.exclude,
            targets: job.targets,
            declared_at: job.declared_at,
            declaration: job.declaration,
            cursor_type: job.cursor_type,
            owner: job.owner,
            overlap: job.overlap,
            on_failure: job.on_failure,
            work: job.work,
        }
    }
}

impl From<dagnet_server::declarations::models::TriggerRecord<TriggerDeclaration>>
    for TriggerRecord
{
    fn from(
        trigger: dagnet_server::declarations::models::TriggerRecord<TriggerDeclaration>,
    ) -> Self {
        TriggerRecord {
            trigger_id: trigger.trigger_id,
            name: trigger.name,
            job_key: trigger.job_key,
            definition_json: trigger.definition_json,
            status: trigger.status,
            last_tick_for: trigger.last_tick_for,
            next_due_at: trigger.next_due_at,
        }
    }
}

impl From<dagnet_server::declarations::models::PersonTriggerRecord<TriggerDeclaration>>
    for PersonTriggerRecord
{
    fn from(
        trigger: dagnet_server::declarations::models::PersonTriggerRecord<TriggerDeclaration>,
    ) -> Self {
        PersonTriggerRecord {
            trigger: trigger.trigger.into(),
            latest_tick: trigger.latest_tick,
            latest_sensor_tick: trigger.latest_sensor_tick,
            upcoming: trigger.upcoming,
            sensor_failing: trigger.sensor_failing,
            declaration: trigger.declaration,
        }
    }
}
