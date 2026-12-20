//! Python node kinds, selector kinds, error codes and messages of Python's node selectors.

pub(crate) const ASSET_KIND: &str = "asset";
pub(crate) const LOADER_KIND: &str = "loader";
pub(crate) const CHECK_KIND: &str = "check";
pub(crate) const NAME_KIND: &str = "name";
pub(crate) const TAG_KIND: &str = "tag";
pub(crate) const PATH_KIND: &str = "path";
pub(crate) const TEST_KIND: &str = "test";
pub(crate) const JOB_KIND: &str = "job";
pub(crate) const NODE_KIND_KIND: &str = "kind";
pub(crate) const SEED_KIND: &str = "seed";
pub(crate) const SOURCE_KIND: &str = "source";
/// `load:<name>` selects a load, a SQL graph node.
pub(crate) const LOAD_KIND: &str = "load";
pub(crate) const SINK_KIND: &str = "sink";
/// The SQL node kinds a job builds as its own output, snapshots being models; sources count only when a loader writes them.
pub(crate) const BUILT_SQL_KINDS: [&str; 4] = ["model", "seed", "load", "sink"];
/// A written selector term that selects by tag.
pub(crate) const TAG_TERM_PREFIX: &str = "tag:";
/// Added under the nodes that more than one member of a job group builds.
pub(crate) const OVERLAP_HINT: &str = "hint: each node is built by exactly one member of a job group; \
select it in one member only, for example with one job-selecting tag per node, or add it to the other \
members' exclude";
pub(crate) const MODEL_RESOURCE: &str = "model";
pub(crate) const SOURCE_RESOURCE: &str = "source";
/// Resource types a SQL model may depend on.
pub(crate) const SQL_MODEL_DEPENDENCY_TYPES: [&str; 6] =
    ["model", "source", "seed", "udf", "table_fn", "dbt_ref"];
pub(crate) const EXPANSION_MARKER: char = '+';
pub(crate) const INTERSECTION_SEPARATOR: char = ',';
pub(crate) const PATTERN_CHARACTERS: [char; 3] = ['*', '?', '['];
pub(crate) const SQL_MODEL_PATH_ROOT: &str = sqlbuild_core::constants::MODELS_PATH;
pub(crate) const CURRENT_DIRECTORY: &str = ".";
pub(crate) const ROOT_DIRECTORY: &str = "/";
pub(crate) const PLANNER_DEFAULT_CODE: &str = "S000";
pub(crate) const UNKNOWN_NAME_CODE: &str = "S007";
pub(crate) const UNKNOWN_TAG_CODE: &str = "S008";
pub(crate) const UNKNOWN_PATH_CODE: &str = "S009";
pub(crate) const UNMAPPED_KIND_CODE: &str = "S010";
pub(crate) const PATH_BETWEEN_CODE: &str = "S011";
pub(crate) const PATH_ROOT_CODE: &str = "S012";
pub(crate) const UNIT_TEST_CODE: &str = "S013";
pub(crate) const PATH_ROOT_ERROR: &str =
    "path selectors require an explicit root: use 'sql/models/' or 'python/nodes/'";
pub(crate) const UNIT_TEST_ONLY_TEST_AND_BUILD: &str =
    "only `sqb test` and `sqb build` accept unit-test selectors";
/// Codes `sqb check` ignores for an exclude token that matches no Python node, such as `kind:udf`.
pub(crate) const IGNORED_EXCLUDE_CODES: [&str; 4] = [
    UNKNOWN_NAME_CODE,
    UNKNOWN_TAG_CODE,
    UNKNOWN_PATH_CODE,
    UNMAPPED_KIND_CODE,
];
