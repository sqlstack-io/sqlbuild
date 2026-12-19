//! Typed job and job group files.

use std::collections::BTreeMap;

use serde::Deserialize;

use dagnet_discovery::orchestration_modules::models::ConditionSource;

use crate::models::DiscoveryFailure;
use crate::project_validation::models::OrchestrationNameFact;
use dagnet_discovery::tree::models::{ReadFailure, StageFailure};

/// Whether a run that starts while one is active waits (`queue`) or is dropped (`skip`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Overlap {
    #[default]
    Queue,
    Skip,
}

/// Whether a schedule starts running or paused when first published.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InitialStatus {
    #[default]
    Running,
    Paused,
}

/// A `[retry]` table: run at most `attempts` times in all, each rerun from failure `delay_seconds` after the last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RetryPolicy {
    pub attempts: u8,
    pub delay_seconds: u32,
}

/// When a group member starts: once the jobs it reads from end (`job`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WaitFor {
    #[default]
    Job,
}

/// What a group member does when a job it depends on failed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DependencyFailure {
    /// Build what can still be built, skipping nodes downstream of the failure.
    #[default]
    Partial,
    /// Do not run the member.
    Skip,
    /// Run every node regardless.
    Run,
}

/// The time of day a group member stops waiting for the jobs it depends on and starts anyway, in a group run a schedule or sensor started.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartBy {
    /// 0 to 23.
    pub hour: u8,
    /// 0 to 59.
    pub minute: u8,
    /// The zone written after the time; `None` reads the time in the zone of the group's schedule.
    pub timezone: Option<String>,
}

/// One level of a group's `[dependencies]`: the group default or one member's override.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DependencySettings {
    pub wait_for: Option<WaitFor>,
    pub on_failure: Option<DependencyFailure>,
    /// A member's latest start, where its value is written; only a member override sets it.
    pub start_by: Option<Positioned<StartBy>>,
    /// A member's earliest start, a time of day read as `start_by` is, where its value is written; only a member override sets it.
    pub not_before: Option<Positioned<StartBy>>,
    /// The other members `wait_for = { exclude = [...] }` keeps a member from waiting for, each where it is written; only a member override sets it.
    pub exclude: Vec<Positioned<String>>,
}

/// A group's `[dependencies]` table: defaults, and per-member overrides keyed by job name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JobGroupDependencies {
    pub defaults: DependencySettings,
    pub members: BTreeMap<String, DependencySettings>,
}

/// A 1-based line and column in a declaration file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct FilePosition {
    pub line: usize,
    pub column: usize,
}

/// A value and where it is written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Positioned<T> {
    pub value: T,
    pub position: FilePosition,
}

/// What starts a job or group on its own: a cron expression or a named calendar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScheduleSource {
    Cron(Positioned<String>),
    Calendar(Positioned<String>),
}

/// A job's or group's `schedule` table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScheduleFile {
    pub source: ScheduleSource,
    pub timezone: Positioned<String>,
    /// RFC 3339 as written; compile checks it and publication parses it.
    pub starts_at: Option<Positioned<String>>,
    pub default_status: InitialStatus,
    /// The 1-based first and last lines it is written on: its `schedule = { ... }` entry or `[schedule]` table.
    pub lines: (usize, usize),
}

/// The fields jobs and groups share.
#[derive(Clone, Debug, PartialEq)]
pub struct RunFile {
    pub name: Positioned<String>,
    pub description: String,
    pub targets: Vec<String>,
    pub owner: Option<String>,
    pub overlap: Overlap,
    /// Each pool the run takes, with how many of its slots.
    pub pools: BTreeMap<String, u32>,
    pub schedule: Option<ScheduleFile>,
    pub retry: Option<RetryPolicy>,
}

/// What a job's runs do: build its selection, clone it from another target, or clean up the target.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum JobWorkFile {
    #[default]
    Build,
    /// `[clone]`: copy the selection from the `from` target into the run's target.
    Clone {
        from: Positioned<String>,
        hard_copy: bool,
        /// `clone.concurrency`: the most relations a run copies at once.
        concurrency: Option<u32>,
    },
    /// `[janitor]`: archive and drop what the target no longer builds; the job has no selection.
    Janitor(JanitorFile),
}

/// A `[janitor]` table; each unset value falls back to the project's `[janitor]` settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct JanitorFile {
    pub retention_days: Option<u32>,
    pub direct_state_history_versions: Option<u32>,
    pub keep_in_use: Option<bool>,
}

/// One `orchestration/jobs/**.toml` file.
#[derive(Clone, Debug, PartialEq)]
pub struct JobFile {
    pub run: RunFile,
    pub work: JobWorkFile,
    /// The job's selection; `None` only for a janitor job, which cleans its whole target.
    pub select: Option<Positioned<String>>,
    pub exclude: Option<Positioned<String>>,
    /// Worker container limits as written; compile checks their values.
    pub resources: Option<Positioned<serde_json::Map<String, serde_json::Value>>>,
    /// `sqb build` flags by name, as JSON values.
    pub settings: BTreeMap<String, serde_json::Value>,
    /// Where each setting's value is written.
    pub setting_positions: BTreeMap<String, FilePosition>,
}

/// One `orchestration/job_groups/**.toml` file.
#[derive(Clone, Debug, PartialEq)]
pub struct JobGroupFile {
    pub run: RunFile,
    pub jobs: Vec<Positioned<String>>,
    /// `[dependencies]`; every override names a job in `jobs`.
    pub dependencies: JobGroupDependencies,
    /// Whether every member runs the version the group started on, rather than the newest when it starts.
    pub pin_version: bool,
}

/// A calendar or sensor module and the declaration it makes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedModule {
    pub name: String,
    pub path: String,
    pub position: FilePosition,
    /// The jobs and groups a sensor starts (`run`) or watches (`run_event`); empty for a calendar.
    pub job_references: Vec<(&'static str, Positioned<String>)>,
    /// A sensor's targets: empty for every target, `None` when they are not written as literals.
    pub targets: Option<Vec<String>>,
    /// What a sensor's `when` selects, as far as its own module shows; `None` when it selects no nodes.
    pub condition: Option<ConditionSource>,
}

/// The calendars, sensors and every module below their folders.
#[derive(Debug, Default)]
pub(crate) struct PythonModules {
    pub(crate) calendars: Vec<NamedModule>,
    pub(crate) sensors: Vec<NamedModule>,
    pub(crate) modules: Vec<String>,
}

/// Every orchestration declaration in a project, checked for layout, names and references.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OrchestrationInventory {
    pub jobs: Vec<(String, JobFile)>,
    pub groups: Vec<(String, JobGroupFile)>,
    pub calendars: Vec<NamedModule>,
    pub sensors: Vec<NamedModule>,
    /// Every Python module under `calendars/` and `sensors/`, which publication imports.
    pub modules: Vec<String>,
}

impl OrchestrationInventory {
    /// Each declared name with its kind and file, for the project-wide name check.
    #[must_use]
    pub fn names(&self) -> Vec<OrchestrationNameFact> {
        let fact = |name: &str, kind: (&'static str, &str), path: &str| OrchestrationNameFact {
            name: name.to_owned(),
            kind: kind.0,
            path: path.to_owned(),
        };
        use crate::orchestration_files::constants::{
            CALENDAR_KIND, GROUP_KIND, JOB_KIND, SENSOR_KIND,
        };
        let mut names: Vec<OrchestrationNameFact> = Vec::new();
        names.extend(
            self.jobs
                .iter()
                .map(|(path, job)| fact(&job.run.name.value, JOB_KIND, path)),
        );
        names.extend(
            self.groups
                .iter()
                .map(|(path, group)| fact(&group.run.name.value, GROUP_KIND, path)),
        );
        names.extend(
            self.calendars
                .iter()
                .map(|module| fact(&module.name, CALENDAR_KIND, &module.path)),
        );
        names.extend(
            self.sensors
                .iter()
                .map(|module| fact(&module.name, SENSOR_KIND, &module.path)),
        );
        names
    }

    /// Whether the project declares anything to orchestrate.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.jobs.is_empty() && self.groups.is_empty() && self.sensors.is_empty()
    }
}

/// Why the orchestration declarations cannot be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OrchestrationFailure {
    /// A layout, file, name or reference error, as `OrchestrationDeclarationError`.
    Declaration(DiscoveryFailure),
    /// A file could not be read the way Python's `read_text` reads it.
    Unreadable {
        relative_path: String,
        failure: ReadFailure,
    },
    Stage(StageFailure),
}

impl From<StageFailure> for OrchestrationFailure {
    fn from(failure: StageFailure) -> Self {
        Self::Stage(failure)
    }
}
