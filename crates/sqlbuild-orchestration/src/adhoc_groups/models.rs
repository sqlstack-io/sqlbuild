//! A build that names jobs with no group, run as an ad hoc group of them: what it froze and what each member builds.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::declarations::models::Definitions;
use crate::declarations::types::JobGroupDefinition;
use crate::run_core::runs::models::{RunKind, RunOrigin};
use crate::runs::constants::LOAD_VERB;
use crate::runs::models::{PinnedJob, RunNarrowing, RunRequest};

/// A build that names jobs, run as a group of them: the group as a declaration would give it, and what each member builds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdhocGroup {
    /// Each member with the members it waits for; every member runs the version the run started on.
    pub declaration: JobGroupDefinition,
    /// What each member builds, frozen as the build of its job alone.
    pub members: BTreeMap<String, AdhocMember>,
}

/// One member of an ad hoc group, frozen as the build of its job alone: what the group's run of it builds, with the command's settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdhocMember {
    /// Its nodes; a node two named jobs select belongs to the first in wait order.
    pub selection: BTreeSet<String>,
    /// The selectors it was narrowed with as typed, as in `job:<name>,<selector>`; unset when named whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub narrowing: Option<RunNarrowing>,
    /// Its job, pinned to the nodes it gives settings to, as an ad hoc build of it pins it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub jobs: BTreeMap<String, PinnedJob>,
    /// The build-wide settings its job gives where the command is silent.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub job_settings: BTreeMap<String, serde_json::Value>,
}

/// A job a build names with no group: a member of the ad hoc group the build runs as.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedJob {
    pub job: String,
    /// The command building the job alone, narrowed as typed.
    pub command: Vec<String>,
    /// The nodes it builds: its own, less those an earlier member builds.
    pub selection: BTreeSet<String>,
    /// The members it waits for, as a declared group's member would: those that build a node its nodes read.
    pub waits: BTreeSet<String>,
    /// The selectors typed after its name, and the command's excludes; `None` when the build names it whole.
    pub narrowing: Option<RunNarrowing>,
}

/// A frozen command's group: each member with its own frozen request.
#[derive(Clone, Debug)]
pub(crate) struct FrozenGroup {
    /// The declared group it names; `None` for jobs a build names with no group.
    pub(crate) group: Option<String>,
    pub(crate) members: Vec<(String, RunRequest)>,
    /// The jobs a build names with no group, in the order they run; empty for a declared group.
    pub(crate) named: Vec<NamedJob>,
}

impl RunRequest {
    /// The group this group run runs: an ad hoc group's own, otherwise its job's declaration in `definitions`.
    #[must_use]
    pub fn group_declaration<'a>(
        &'a self,
        definitions: &'a Definitions,
    ) -> Option<&'a JobGroupDefinition> {
        self.adhoc_group
            .as_ref()
            .map(|group| &group.declaration)
            .or_else(|| {
                self.job_key
                    .as_ref()
                    .and_then(|name| definitions.groups.get(name))
            })
    }

    /// Whether a queued run may start at `now`: only a retry still waiting out its delay may not.
    #[must_use]
    pub fn due(&self, now: DateTime<Utc>) -> bool {
        self.retry.is_none_or(|retry| retry.not_before <= now)
    }

    /// Whether a person's command froze this run: an ad-hoc run, or the run of a job a build naming it froze, which pins the job as an ad-hoc build does; a published job's run pins none.
    #[must_use]
    pub fn person_build(&self) -> bool {
        self.kind == RunKind::Adhoc || (self.kind == RunKind::Job && !self.jobs.is_empty())
    }

    /// The `sqb` command the run's worker plans as: `load` for a person's load, else the run's command.
    #[must_use]
    pub const fn command_name(&self) -> &'static str {
        if self.load {
            LOAD_VERB
        } else {
            self.command.as_str()
        }
    }

    /// Whether the run took its cursor window from another run: a group member, a retry, a rerun or a run selecting from a past run, whose selection need not use it.
    #[must_use]
    pub fn inherits_window(&self) -> bool {
        self.parent_run_id.is_some() || self.origin == RunOrigin::Rerun || self.inherited_window
    }
}
