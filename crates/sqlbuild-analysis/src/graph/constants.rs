//! Python's planner selector syntax, error codes and messages the graph reproduces.

pub use sqlbuild_selector_syntax::selector::constants::{
    AUDIT_KIND, FAILED_KIND, JOB_GROUP_KIND, JOBPATH_KIND, RUN_KIND, RUN_SELECTOR_KINDS,
    SKIPPED_KIND,
};
pub(crate) use sqlbuild_selector_syntax::selector::constants::{
    EMPTY_SELECTOR_CODE, EXPANSION_MARKER, FOLDER_SEPARATOR, INTERSECTION_SEPARATOR, JOB_KIND,
    KIND_SEPARATOR, LOAD_RESOURCE, NAME_KIND, NODE_KIND_KIND, PATH_KIND, PATH_SELECTOR_CODE,
    PATH_SEPARATOR, SEED_RESOURCE, SOURCE_RESOURCE, TAG_KIND, TEST_KIND, UNMAPPED_KINDS,
};

pub(crate) const MODEL_RESOURCE: &str = "model";
pub(crate) const UDF_RESOURCE: &str = "udf";
pub(crate) const TABLE_FUNCTION_RESOURCE: &str = "table_fn";
pub(crate) const SQL_TEST_RESOURCE: &str = "sql_test";
pub(crate) const PATTERN_CHARACTERS: [char; 3] = ['*', '?', '['];
pub(crate) const MODEL_ROOT: &str = "sql/models";
pub(crate) const MODEL_ROOT_PREFIX: &str = "sql/models/";
pub(crate) const SQL_FILE_SUFFIX: &str = ".sql";
/// The folder every job is declared in, relative to the project.
pub(crate) const JOBS_ROOT: &str = "orchestration/jobs";
/// The node kinds `kind:` selects, as the catalog names them: SQL resources, then Python nodes.
pub(crate) const SELECTABLE_NODE_KINDS: [&str; 10] = [
    "model", "source", "load", "seed", "udf", "table_fn", "function", "asset", "loader", "check",
];
/// `kind:function` selects both function kinds.
pub(crate) const FUNCTION_KIND_ALIAS: &str = "function";
pub(crate) const SUGGESTION_CUTOFF: f64 = 0.8;
pub(crate) const SUGGESTION_LIMIT: usize = 3;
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
pub(crate) const DEFAULT_UNIQUE_ID_PREFIX: &str = "model";
