//! The project graph, the resources it is built from and selector failures.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::assembly::project::types::ObjectKey;
use crate::graph::constants::{JOB_GROUP_KIND, JOB_KIND, JOBPATH_KIND, NAME_KIND};
use crate::graph::errors::SelectorError;

/// Dependency lists indexed without losing project insertion order.
#[derive(Debug, Default)]
pub(crate) struct OrderedEdges {
    pub(crate) entries: Vec<(ObjectKey, Vec<ObjectKey>)>,
    pub(crate) index: HashMap<ObjectKey, usize>,
}

/// One graph resource in project order: its key, upstream keys, tags and model folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphResource {
    pub key: ObjectKey,
    pub deps: Vec<ObjectKey>,
    pub tags: Vec<String>,
    /// A model's directory relative to the project, `models/` prefix optional; `None` otherwise.
    pub folder: Option<String>,
}

/// Python's `ProjectGraph` indexes, each in Python's dict insertion order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectGraph {
    /// Lineage edges with SQL tests stripped.
    pub upstream: Vec<(ObjectKey, Vec<ObjectKey>)>,
    /// Inverted edges, each list sorted by `(resource type, name)`.
    pub downstream: Vec<(ObjectKey, Vec<ObjectKey>)>,
    /// Tag to keys, keys in first-tagged order.
    pub tags: Vec<(String, Vec<ObjectKey>)>,
    /// Model key to its folder below `models/`.
    pub paths: Vec<(ObjectKey, String)>,
    /// Selector name to key; a later resource with the same name replaces the key in place.
    pub names: Vec<(String, ObjectKey)>,
    pub(crate) upstream_index: HashMap<ObjectKey, usize>,
    pub(crate) downstream_index: HashMap<ObjectKey, usize>,
    pub(crate) name_index: HashMap<String, usize>,
    /// Each job and job group's resolved selection, or why it fails; `None` until a command attaches jobs.
    pub jobs: Option<BTreeMap<String, Result<BTreeSet<ObjectKey>, SelectorError>>>,
    /// The names in `jobs` that are job groups, which `job_group:` selects and `job:` refuses.
    pub job_groups: BTreeSet<String>,
    /// Each attached job's declaration file relative to the project, such as `orchestration/jobs/billing/post.toml`, or `None` where its catalog does not know it; `jobpath:` selects by it.
    pub job_files: BTreeMap<String, Option<String>>,
    /// The functions each job's selectors name without walking the graph, which alone take its settings; a job absent here gives them to every function it selects.
    pub job_functions: Option<BTreeMap<String, BTreeSet<ObjectKey>>>,
    /// The audit names `audit:` selects; `None` where a command cannot select audits.
    pub audits: Option<BTreeSet<String>>,
    /// What each run named by `run:`, `failed:` or `skipped:` selected, by the ID as typed; `None` until a command attaches them.
    pub runs: Option<BTreeMap<String, RunResults>>,
}

/// A past run's results as selector keys; audits are `("audit", name)` keys.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunResults {
    /// Everything the run selected.
    pub selected: BTreeSet<ObjectKey>,
    /// What didn't succeed: failed, cancelled and never-reached nodes, and failed audits.
    pub failed: BTreeSet<ObjectKey>,
    /// What the run skipped because something it depends on failed.
    pub skipped: BTreeSet<ObjectKey>,
}

/// What one job or job group selects: its own selector tokens, its member jobs, or resolved keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JobSelection {
    /// A job's selector tokens, and where they are not as written, such as a frozen run's node names, its `(select, exclude)` as written, which decide the functions that take its settings.
    Job {
        select: Vec<String>,
        exclude: Vec<String>,
        written: Option<(Vec<String>, Vec<String>)>,
        /// The file the job is declared in, relative to the project; `None` where the catalog does not know it, such as a frozen run's pinned jobs.
        file: Option<String>,
    },
    JobGroup {
        members: Vec<String>,
    },
    /// A selection already resolved, such as a published job's, with its `(select, exclude)` as written where known; without them, every function it selects takes its settings.
    Resolved {
        keys: Vec<ObjectKey>,
        written: Option<(Vec<String>, Vec<String>)>,
        /// As for [`JobSelection::Job`].
        file: Option<String>,
        /// Whether it is a job group's, which `job_group:` selects.
        group: bool,
    },
    /// A job the command cannot select, such as a janitor job, or a clone job in a build; naming it is an error, `job '<name>' <reason>`.
    Unselectable {
        reason: String,
    },
}

/// One parsed selector token: `kind:value` (kind `name` when bare) or `start~end`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParsedSelector {
    Kind {
        kind: String,
        value: String,
        upstream: bool,
        downstream: bool,
    },
    Path {
        start: String,
        end: String,
        upstream: bool,
        downstream: bool,
    },
}

impl ParsedSelector {
    /// Whether this selects whole jobs: `job:<name>`, `job_group:<name>`, `jobpath:<path>`, or a bare name that `only_a_job` says names only a job, without expansion.
    pub fn selects_whole_job(&self, only_a_job: impl Fn(&str) -> bool) -> bool {
        match self {
            Self::Kind {
                kind,
                value,
                upstream: false,
                downstream: false,
            } => {
                kind == JOB_KIND
                    || kind == JOB_GROUP_KIND
                    || kind == JOBPATH_KIND
                    || (kind == NAME_KIND && only_a_job(value))
            }
            _ => false,
        }
    }
}

/// Which resources `expand_required_build_resources` adds around a selected scope.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuildResources {
    pub upstream_functions: bool,
    pub upstream_seeds: bool,
    pub downstream_functions: bool,
}

impl BuildResources {
    /// What `--select`/`--exclude` resolution adds: upstream functions only.
    pub const SELECTION: Self = Self {
        upstream_functions: true,
        upstream_seeds: false,
        downstream_functions: false,
    };
}

/// Python's `ProjectGraph` indexes as handed in, in Python's dict order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GraphIndexes {
    pub names: Vec<(String, ObjectKey)>,
    pub upstream: Vec<(ObjectKey, Vec<ObjectKey>)>,
    pub downstream: Vec<(ObjectKey, Vec<ObjectKey>)>,
    pub tags: Vec<(String, Vec<ObjectKey>)>,
    pub paths: Vec<(ObjectKey, String)>,
}

/// Which edge direction a graph query follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeDirection {
    Upstream,
    Downstream,
}
