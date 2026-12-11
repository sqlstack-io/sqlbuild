//! Python's planner selector syntax, error codes and messages the graph reproduces.

pub(crate) const MODEL_RESOURCE: &str = "model";
pub(crate) const SOURCE_RESOURCE: &str = "source";
/// A load's key `("load", name)`; `load:<name>` selects it.
pub(crate) const LOAD_RESOURCE: &str = "load";
pub(crate) const SEED_RESOURCE: &str = "seed";
pub(crate) const UDF_RESOURCE: &str = "udf";
pub(crate) const TABLE_FUNCTION_RESOURCE: &str = "table_fn";
pub(crate) const SQL_TEST_RESOURCE: &str = "sql_test";
pub(crate) const EXPANSION_MARKER: char = '+';
pub(crate) const PATH_SEPARATOR: char = '~';
pub(crate) const KIND_SEPARATOR: char = ':';
pub(crate) const FOLDER_SEPARATOR: char = '/';
pub(crate) const INTERSECTION_SEPARATOR: char = ',';
pub(crate) const PATTERN_CHARACTERS: [char; 3] = ['*', '?', '['];
pub(crate) const MODEL_ROOT: &str = "sql/models";
pub(crate) const MODEL_ROOT_PREFIX: &str = "sql/models/";
pub(crate) const SQL_FILE_SUFFIX: &str = ".sql";
pub(crate) const TAG_KIND: &str = "tag";
pub(crate) const PATH_KIND: &str = "path";
pub(crate) const TEST_KIND: &str = "test";
/// `job:<name>` selects what one job selects.
pub const JOB_KIND: &str = "job";
/// `job_group:<name>` selects what a job group's member jobs select; `job:` selects jobs only.
pub const JOB_GROUP_KIND: &str = "job_group";
/// `jobpath:<folder>/` selects what the jobs declared in a folder below [`JOBS_ROOT`], or its subfolders, select.
pub const JOBPATH_KIND: &str = "jobpath";
/// The folder every job is declared in, relative to the project.
pub(crate) const JOBS_ROOT: &str = "orchestration/jobs";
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
pub(crate) const NODE_KIND_KIND: &str = "kind";
/// The node kinds `kind:` selects, as the catalog names them: SQL resources, then Python nodes.
pub(crate) const SELECTABLE_NODE_KINDS: [&str; 10] = [
    "model", "source", "load", "seed", "udf", "table_fn", "function", "asset", "loader", "check",
];
/// `kind:function` selects both function kinds.
pub(crate) const FUNCTION_KIND_ALIAS: &str = "function";
/// Selector kinds Python parses but `sqb compile` cannot map to a compiled resource.
pub(crate) const UNMAPPED_KINDS: [&str; 3] = ["asset", "loader", "check"];
pub(crate) const SUGGESTION_CUTOFF: f64 = 0.8;
pub(crate) const SUGGESTION_LIMIT: usize = 3;
pub(crate) const EMPTY_SELECTOR_CODE: &str = "S001";
pub(crate) const MISPLACED_MARKER_CODE: &str = "S002";
pub(crate) const PATH_SELECTOR_CODE: &str = "S003";
pub(crate) const MISSING_NAME_CODE: &str = "S004";
pub(crate) const UNKNOWN_KIND_CODE: &str = "S005";
pub(crate) const EMPTY_VALUE_CODE: &str = "S006";
pub(crate) const UNKNOWN_NAME_CODE: &str = "S007";
pub(crate) const UNKNOWN_TAG_CODE: &str = "S008";
pub(crate) const UNKNOWN_PATH_CODE: &str = "S009";
pub(crate) const UNMAPPED_KIND_CODE: &str = "S010";
pub(crate) const PATH_ROOT_CODE: &str = "S012";
pub(crate) const UNIT_TEST_CODE: &str = "S013";
pub const PLANNER_DEFAULT_CODE: &str = "S000";
pub(crate) const PATH_ROOT_ERROR: &str =
    "path selectors require an explicit root: use 'sql/models/' or 'python/nodes/'";
pub(crate) const UNIT_TEST_ONLY_TEST_AND_BUILD: &str =
    "only `sqb test` and `sqb build` accept unit-test selectors";
/// `difflib.SequenceMatcher` treats an element as popular only in sequences this long.
pub(crate) const NAME_KIND: &str = "name";
pub(crate) const DEFAULT_UNIQUE_ID_PREFIX: &str = "model";
