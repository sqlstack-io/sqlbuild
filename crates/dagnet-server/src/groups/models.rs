use chrono::{DateTime, TimeDelta, Timelike, Utc};
use dagnet_control::scheduler::main::next_schedule_time::next_schedule_time;
use dagnet_control::scheduler::models::Schedule;
use dagnet_store::store::errors::ControlError;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;
/// A virtual parent shares run controls, but only its physical children claim node writers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JobGroupDefinition<J> {
    #[serde(flatten)]
    pub job: J,
    pub jobs: BTreeMap<String, BTreeSet<String>>,
    /// Each member's node-level reasons to wait for the members in `jobs`; members without one are left out.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub wait_reasons: BTreeMap<String, Vec<WaitReason>>,
    /// Each member whose `[dependencies] on_failure` is not `partial`, with its policy.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub dependency_failure: BTreeMap<String, DependencyFailure>,
    /// Each member that starts by a deadline whether or not the members it runs after have ended; only members under `on_failure = "run"`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub start_by: BTreeMap<String, StartBy>,
    /// Each member that starts no earlier than a time of day, however early the members it runs after end, in a group run a schedule or sensor started.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub not_before: BTreeMap<String, StartBy>,
    /// Each member's upstream members, by lineage, that `wait_for = { exclude }` keeps it from waiting for; they are left out of `jobs`, and their outcome doesn't affect it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub not_waited_for: BTreeMap<String, BTreeSet<String>>,
    /// Whether every member runs the version the group run started on; otherwise each member runs the newest published version when it starts.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pin_version: bool,
}

impl<J> JobGroupDefinition<J> {
    /// What `member` does when a job it depends on failed.
    #[must_use]
    pub fn member_dependency_failure(&self, member: &str) -> DependencyFailure {
        self.dependency_failure
            .get(member)
            .copied()
            .unwrap_or_default()
    }

    /// The first member whose `start_by` can't be honoured: it names no member, its member doesn't run regardless of failures, or its time or zone is not valid.
    #[must_use]
    pub fn unusable_start_by(&self) -> Option<&str> {
        self.first_unusable(&self.start_by, |member| {
            self.member_dependency_failure(member) == DependencyFailure::Run
        })
    }

    /// The first member whose `not_before` can't be honoured: it names no member, or its time or zone is not valid.
    #[must_use]
    pub fn unusable_not_before(&self) -> Option<&str> {
        self.first_unusable(&self.not_before, |_| true)
    }

    /// The first member in `times` that names no member, that `allowed` refuses, or whose time or zone is not valid.
    fn first_unusable<'a>(
        &self,
        times: &'a BTreeMap<String, StartBy>,
        allowed: impl Fn(&str) -> bool,
    ) -> Option<&'a str> {
        times
            .iter()
            .find(|(member, time)| {
                !self.jobs.contains_key(*member)
                    || !allowed(member)
                    || time.first_after(DateTime::UNIX_EPOCH).is_err()
            })
            .map(|(member, _)| member.as_str())
    }

    /// The first member that excludes, through `not_waited_for`, a job that is not another member, itself, or a job it also waits for.
    #[must_use]
    pub fn unusable_exclusion(&self) -> Option<&str> {
        self.not_waited_for
            .iter()
            .find(|(member, excluded)| {
                self.jobs
                    .get(*member)
                    .is_none_or(|waits| !waits.is_disjoint(excluded))
                    || excluded.contains(*member)
                    || !excluded.is_subset(&self.jobs.keys().cloned().collect())
            })
            .map(|(member, _)| member.as_str())
    }

    /// When `member` may start at the earliest, in a group run a schedule or sensor started for `started_for`: the first `not_before` at or after it; `None` when it has none, and an error when it is no valid time and zone.
    pub fn member_floor(
        &self,
        member: &str,
        started_for: DateTime<Utc>,
    ) -> Result<Option<DateTime<Utc>>, ControlError> {
        self.not_before
            .get(member)
            .map(|not_before| not_before.first_after(started_for - TimeDelta::seconds(1)))
            .transpose()
    }

    /// When `member` stops waiting for the members it runs after, in a group run a schedule or sensor started for `started_for`; `None` when it always waits, and an error when its `start_by` is no valid time and zone.
    pub fn member_deadline(
        &self,
        member: &str,
        started_for: DateTime<Utc>,
    ) -> Result<Option<DateTime<Utc>>, ControlError> {
        self.start_by
            .get(member)
            .map(|start_by| start_by.first_after(started_for))
            .transpose()
    }
}

/// A group member's time of day: for `start_by`, when it starts whether or not the members it runs after have ended; for `not_before`, the earliest it starts; both in a group run a schedule or sensor started.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct StartBy {
    /// The time of day, as `HH:MM`.
    pub time: String,
    /// The time zone the time is read in, such as `Europe/London`.
    pub timezone: String,
}

impl StartBy {
    /// The first moment after `start` that the clock in the zone reads this time, by the rule a cron schedule follows on a night the clocks change: a time that occurs twice counts the second time, and a time the clocks skip counts when they skip it; an error when the time or zone is not valid.
    pub fn first_after(&self, start: DateTime<Utc>) -> Result<DateTime<Utc>, ControlError> {
        let time = chrono::NaiveTime::parse_from_str(&self.time, "%H:%M").map_err(|error| {
            ControlError::Invalid(format!("start_by time '{}': {error}", self.time))
        })?;
        let daily = Schedule::Cron {
            expression: format!("{} {} * * *", time.minute(), time.hour()),
            timezone: self.timezone.clone(),
        };
        next_schedule_time(&daily, start)?
            .ok_or_else(|| ControlError::Invalid("a daily time has no next occurrence".into()))
    }
}

/// A group's members by what each waits for: every upstream member by lineage, those it waits for, and those `wait_for = { exclude }` keeps it from waiting for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GroupWaits {
    pub lineage: BTreeMap<String, BTreeSet<String>>,
    pub waits: BTreeMap<String, BTreeSet<String>>,
    pub not_waited_for: BTreeMap<String, BTreeSet<String>>,
}

/// One reason a member waits: `from_node` of `upstream_job` feeds its `to_node`, directly or through nodes no member selects.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WaitReason {
    pub upstream_job: String,
    pub from_node: String,
    pub to_node: String,
}

/// What a group member does when a job it depends on failed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DependencyFailure {
    /// Build what can still be built, skipping nodes downstream of the failed ones.
    #[default]
    Partial,
    /// Do not run the member: its nodes end skipped.
    Skip,
    /// Run every node regardless.
    Run,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct JobMember {
    pub job_key: String,
    /// Members this one waits for, from the lineage between their nodes.
    pub waits_for: BTreeSet<String>,
    /// Node by node, why it waits for each of `waits_for`; a wait with none follows lineage through another member.
    pub reasons: Vec<WaitReason>,
    /// When it starts whether or not the members it waits for have ended; `None` when it always waits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_by: Option<StartBy>,
    /// The earliest it starts in a run a schedule or sensor started, however early the members it waits for end; `None` when it starts once they have.
    pub not_before: Option<StartBy>,
    /// Members upstream of it by lineage that it does not wait for, by `wait_for = { exclude }`; `reasons` names their links too.
    pub not_waited_for: BTreeSet<String>,
}

/// Each member job's waits, why it waits (the first lineage edge found, as node and upstream), and its cycles.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JobGroupWaits {
    pub edges: BTreeMap<String, BTreeSet<String>>,
    pub reasons: BTreeMap<(String, String), (String, String)>,
    pub cycles: Vec<JobGroupCycle>,
}

impl JobGroupWaits {
    /// One line per cycle in job group `group`, then the shared-read hint when a cycle passes through a shared node.
    #[must_use]
    pub fn cycle_message(&self, group: &str, shared_read_hint: &str) -> Option<String> {
        if self.cycles.is_empty() {
            return None;
        }
        let mut lines: Vec<String> = self
            .cycles
            .iter()
            .map(|cycle| {
                format!(
                    "group dependencies contain a cycle in job group {group}: {}",
                    cycle.description
                )
            })
            .collect();
        if self.cycles.iter().any(|cycle| cycle.shared_read) {
            lines.push(shared_read_hint.to_owned());
        }
        Some(lines.join("\n"))
    }
}

/// Members that wait on each other, named as one cycle among them with a reason per wait.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobGroupCycle {
    pub description: String,
    /// Whether a wait in the cycle reads a shared node.
    pub shared_read: bool,
}
/// Which published version a group run's members run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum VersionPolicy {
    /// Each member runs the newest published version when it starts; the group's default.
    Newest,
    /// Every member runs the version the group run started on: `pin_version = true`.
    Pinned,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RunStatus {
    Queued,
    Launched,
    Running,
    Unresponsive,
    Success,
    Warn,
    Failed,
    Cancelled,
    /// A group member the group did not run because a job it depends on failed.
    Skipped,
    /// A group member that ran, failed nothing of its own, and skipped nodes because another member's nodes did not succeed.
    Blocked,
}

impl RunStatus {
    /// Only the worker's container moves a run past launching, by starting it and then ending it, so such a run's container ran; a cancel can end it too, and monitoring then finds no container.
    #[must_use]
    pub const fn past_launch(self) -> bool {
        !matches!(self, RunStatus::Queued | RunStatus::Launched)
    }

    /// A manual retry can take the place of an unclaimed automatic retry, but not a first attempt queued by a retry of the entire group.
    pub fn retry_source(
        self,
        job: &str,
        (cancelling, claimed): (bool, bool),
        (automatic, attempt): (bool, Option<u8>),
    ) -> Result<RetrySource, ControlError> {
        if cancelling && !self.is_terminal() {
            return Err(ControlError::Invalid(format!(
                "{job} is being cancelled; retry it once it ends"
            )));
        }
        match self {
            Self::Queued if !claimed && automatic && attempt.is_some() => Ok(RetrySource::Replace),
            Self::Queued => Err(ControlError::Invalid(format!("{job} hasn't started yet"))),
            Self::Launched | Self::Running | Self::Unresponsive => Ok(RetrySource::Stop),
            _ => Ok(RetrySource::Ended),
        }
    }

    #[must_use]
    pub const fn is_terminal(self) -> bool {
        !matches!(
            self,
            Self::Queued | Self::Launched | Self::Running | Self::Unresponsive
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RetrySource {
    Replace,
    Stop,
    Ended,
}

impl RetrySource {
    #[must_use]
    pub fn attempt(self, latest: Option<u8>) -> u8 {
        match self {
            Self::Replace => latest.unwrap_or(2),
            Self::Stop | Self::Ended => latest.unwrap_or(1).saturating_add(1),
        }
    }
}

/// One member of a group as the group's rules read it: its run, job, status and, for a readable member being retried, its attempt.
#[derive(Clone, Copy, Debug)]
pub struct JobGroupMember<'a> {
    pub run_id: Uuid,
    pub job_key: &'a str,
    pub status: RunStatus,
    pub attempt: Option<u8>,
}

/// Why the scheduler cannot claim a queued run yet. Runs outside the listed location and target are counted, never named.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum QueueWait {
    /// Its group run has not started yet, or is stopping.
    GroupParent { run_id: Uuid },
    /// A job this one runs after in the same group has not finished.
    UpstreamJob {
        run_id: Uuid,
        job_key: String,
        /// The upstream job's attempt when the group is retrying it; absent for its first attempt.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        attempt: Option<u8>,
    },
    /// Another run of the same job is running.
    JobRunning { run_id: Uuid },
    /// Running runs of the same location and target hold the slots of a pool this run takes.
    PoolFull { pool: String, holders: Vec<Uuid> },
    /// An earlier queued run takes the same pool, so it goes first.
    EarlierRun { run_id: Option<Uuid>, pool: String },
    /// A running run of this location holds the local DuckDB or SQLite file this run's target uses, which one run opens at a time; one running for another target is not named.
    DatabaseFile { file: String, holders: Vec<Uuid> },
    /// An earlier queued run of this location uses the same database file, so it goes first; one queued for another target is not named.
    EarlierFileRun { run_id: Option<Uuid>, file: String },
    /// An automatic retry waits out the job's retry delay.
    RetryDelay { attempt: u8, due_at: DateTime<Utc> },
    /// A group member waits for its `not_before` time of day, `time` in `timezone`, which falls at `due_at`.
    NotBefore {
        time: String,
        timezone: String,
        due_at: DateTime<Utc>,
    },
}
impl<J> JobGroupDefinition<J> {
    /// What a group's `pin_version` declares.
    #[must_use]
    pub const fn declared_policy(&self) -> VersionPolicy {
        if self.pin_version {
            VersionPolicy::Pinned
        } else {
            VersionPolicy::Newest
        }
    }

    #[must_use]
    pub fn upstream_jobs(&self, name: &str) -> BTreeSet<&str> {
        crate::groups::_helpers::graph::upstream_jobs(&self.jobs, name)
    }
    pub fn past_start_by(
        &self,
        name: &str,
        started_for: Option<DateTime<Utc>>,
        now: DateTime<Utc>,
    ) -> Result<bool, ControlError> {
        let Some(start) = started_for else {
            return Ok(false);
        };
        Ok(self
            .member_deadline(name, start)?
            .is_some_and(|deadline| deadline <= now))
    }
    /// A manual attempt has no scheduled start and ignores both time bounds.
    pub fn child_waits<'a>(
        &self,
        (parent_id, running): (Uuid, bool),
        members: impl Iterator<Item = JobGroupMember<'a>> + Clone,
        (name, started_for, now): (&str, Option<DateTime<Utc>>, DateTime<Utc>),
    ) -> Result<Vec<QueueWait>, ControlError> {
        let dependencies = self.upstream_jobs(name);
        if !running
            || (self.member_dependency_failure(name) == DependencyFailure::Skip
                && JobGroupMember::failed_upstream(members.clone(), &dependencies).is_some())
        {
            return Ok(vec![QueueWait::GroupParent { run_id: parent_id }]);
        }
        if self.past_start_by(name, started_for, now)? {
            return Ok(Vec::new());
        }
        let mut waits: Vec<QueueWait> = members
            .clone()
            .filter(|member| dependencies.contains(member.job_key) && !member.status.is_terminal())
            .map(|member| QueueWait::UpstreamJob {
                run_id: member.run_id,
                job_key: member.job_key.to_owned(),
                attempt: member.attempt,
            })
            .collect();
        waits.extend(self.not_before_wait((name, started_for, now), members, &dependencies)?);
        Ok(waits)
    }

    /// Member `name`'s wait for its `not_before` time in `group`'s run, while `now` is before it; none in a run or a member retry a person started, and none once a member it runs after ended without success, so its `on_failure` applies at once.
    fn not_before_wait<'a>(
        &self,
        (name, started_for, now): (&str, Option<DateTime<Utc>>, DateTime<Utc>),
        members: impl Iterator<Item = JobGroupMember<'a>>,
        dependencies: &BTreeSet<&str>,
    ) -> Result<Option<QueueWait>, ControlError> {
        let Some(started_for) = started_for else {
            return Ok(None);
        };
        let Some(not_before) = self.not_before.get(name) else {
            return Ok(None);
        };
        if JobGroupMember::failed_upstream(members, dependencies).is_some() {
            return Ok(None);
        }
        let Some(due_at) = self.member_floor(name, started_for)? else {
            return Ok(None);
        };
        Ok((now < due_at).then(|| QueueWait::NotBefore {
            time: not_before.time.clone(),
            timezone: not_before.timezone.clone(),
            due_at,
        }))
    }
}
impl<'a> JobGroupMember<'a> {
    /// The upstream member, of `dependencies`, that ended without success, the root cause first: one that failed, then one that was cancelled, before one only skipped or blocked because of them; none while any still runs.
    pub fn failed_upstream(
        members: impl Iterator<Item = JobGroupMember<'a>>,
        dependencies: &BTreeSet<&str>,
    ) -> Option<JobGroupMember<'a>> {
        let upstream: Vec<JobGroupMember<'a>> = members
            .filter(|member| dependencies.contains(member.job_key))
            .collect();
        if upstream.iter().any(|member| !member.status.is_terminal()) {
            return None;
        }
        upstream
            .into_iter()
            .filter(|member| !matches!(member.status, RunStatus::Success | RunStatus::Warn))
            .min_by_key(|member| match member.status {
                RunStatus::Skipped | RunStatus::Blocked => 2,
                RunStatus::Cancelled => 1,
                _ => 0,
            })
    }
}
