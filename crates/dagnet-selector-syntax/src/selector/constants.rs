//! Python's planner selector syntax and the S-codes it refuses a token with.

pub const SOURCE_RESOURCE: &str = "source";
/// A load's key `("load", name)`; `load:<name>` selects it.
pub const LOAD_RESOURCE: &str = "load";
pub const SEED_RESOURCE: &str = "seed";
/// A model sink's key `("sink", "<model>.<sink>")`; `sink:<model>.<sink>` selects it.
pub const SINK_RESOURCE: &str = "sink";
pub const EXPANSION_MARKER: char = '+';
pub const PATH_SEPARATOR: char = '~';
pub const KIND_SEPARATOR: char = ':';
pub const FOLDER_SEPARATOR: char = '/';
pub const INTERSECTION_SEPARATOR: char = ',';
pub const TAG_KIND: &str = "tag";
pub const PATH_KIND: &str = "path";
pub const TEST_KIND: &str = "test";
pub const JOB_KIND: &str = "job";
/// `job_group:<name>` selects what a job group's member jobs select; `job:` selects jobs only.
pub const JOB_GROUP_KIND: &str = "job_group";
/// `jobpath:<folder>/` selects what the jobs declared in a folder below `orchestration/jobs`, or its subfolders, select.
pub const JOBPATH_KIND: &str = "jobpath";
/// `audit:<name>` selects an audit by name, as its key `("audit", name)`.
pub const AUDIT_KIND: &str = "audit";
/// `run:<id>` selects what a past run selected.
pub const RUN_KIND: &str = "run";
/// `failed:<id>` selects what didn't succeed in a past run: nodes and audits.
pub const FAILED_KIND: &str = "failed";
/// `skipped:<id>` selects what a past run skipped.
pub const SKIPPED_KIND: &str = "skipped";
/// The selector kinds that name a past run.
pub const RUN_SELECTOR_KINDS: [&str; 3] = [RUN_KIND, FAILED_KIND, SKIPPED_KIND];
pub const NODE_KIND_KIND: &str = "kind";
/// Selector kinds Python parses but a compile cannot map to a compiled resource.
pub const UNMAPPED_KINDS: [&str; 3] = ["asset", "loader", "check"];
/// Every kind a token may name before `:`.
pub const SELECTOR_KINDS: [&str; 18] = [
    SEED_RESOURCE,
    SOURCE_RESOURCE,
    LOAD_RESOURCE,
    SINK_RESOURCE,
    TAG_KIND,
    PATH_KIND,
    TEST_KIND,
    JOB_KIND,
    JOB_GROUP_KIND,
    JOBPATH_KIND,
    NODE_KIND_KIND,
    AUDIT_KIND,
    RUN_KIND,
    FAILED_KIND,
    SKIPPED_KIND,
    UNMAPPED_KINDS[0],
    UNMAPPED_KINDS[1],
    UNMAPPED_KINDS[2],
];
/// The kind of a bare name, which names one node.
pub const NAME_KIND: &str = "name";
pub const EMPTY_SELECTOR_CODE: &str = "S001";
pub const MISPLACED_MARKER_CODE: &str = "S002";
pub const PATH_SELECTOR_CODE: &str = "S003";
pub const MISSING_NAME_CODE: &str = "S004";
pub const UNKNOWN_KIND_CODE: &str = "S005";
pub const EMPTY_VALUE_CODE: &str = "S006";
