//! Public constants of compiled project.

use sqlbuild_selector_syntax::selector::constants::{JOB_GROUP_KIND, JOBPATH_KIND};

pub const SKIP_ACTION: &str = "skip";

/// A node's skip mode when it blocks everything downstream of it.
pub const HARD_SKIP_MODE: &str = "hard";
/// The skip mode of a node that did not run but kept what it last produced.
pub const SOFT_SKIP_MODE: &str = "soft";

/// A node result's status when it failed; its failure record says why.
pub const FAILED_STATUS: &str = "failed";

pub const NO_CHANGE_REASON: &str = "no_change";

/// Why an up-to-date node succeeded without building, as a run's node list shows it.
pub const UNCHANGED_REASON: &str = "unchanged since its last build";

/// The shortest gap between two progress reports for one running node.
pub const PROGRESS_INTERVAL: std::time::Duration = std::time::Duration::from_secs(10);

/// Selector kinds that can name a job: `job:<name>`, `job_group:<name>`, `jobpath:<folder>` and a bare name.
pub const JOB_SELECTOR_KINDS: [&str; 4] = ["job", JOB_GROUP_KIND, "name", JOBPATH_KIND];

/// Separates the parts of an intersection selector.
pub const SELECTOR_INTERSECTION: char = ',';

/// The key prefix of a SQL unit test's result, as the snapshot names it.
pub const SQL_TEST_KEY_PREFIX: &str = "sql_test:";
/// The key prefix of a selected audit; its check facts, not a node row, record its result.
pub const AUDIT_KEY_PREFIX: &str = "audit:";

/// The sensor argument naming the job it starts, as the orchestration inventory labels it.
pub(crate) const SENSOR_RUN_ARGUMENT: &str = "run";

pub const CONTRACT_KEY: &str = "contract";

pub const INCREMENTAL_MODE_KEY: &str = "incremental_mode";

/// The build settings a job run's `--changed` reach reads, and the reach every job run uses.
pub const CHANGED_SETTING: &str = "changed";
pub const REACH_SETTING: &str = "reach";
/// A job run reaches its whole selection: `reach` only stops builds that are not a job's run.
pub const JOB_RUN_REACH: &str = "all";
/// What a job run with `changed: True` counts when `[changes] counts` is not set: every change.
pub const JOB_RUN_COUNTS: [&str; 2] = ["definition", "source_data"];
/// Plan metadata naming the jobs whose own audits a build lets fail.
pub const JOB_IGNORED_AUDIT_FAILURES_KEY: &str = "job_ignored_audit_failures";
/// Plan metadata naming the jobs whose own models a build rebuilds from scratch.
pub const JOB_FULL_REFRESH_KEY: &str = "job_full_refresh";
/// Plan metadata mapping each named job with a `warehouse` to its named-warehouse entry.
pub const JOB_WAREHOUSES_KEY: &str = "job_warehouses";
/// Plan metadata mapping each model with its own `warehouse` to its named-warehouse entry.
pub const MODEL_WAREHOUSES_KEY: &str = "model_warehouses";
/// A named-warehouse entry's name from the target's `[targets.<target>.warehouses]`.
pub const NAMED_WAREHOUSE_NAME_KEY: &str = "name";
/// A named-warehouse entry's warehouse, `None` when the name is not applied.
pub const NAMED_WAREHOUSE_WAREHOUSE_KEY: &str = "warehouse";
/// A named-warehouse entry's reason its name is not applied, such as `duckdb has no warehouse`.
pub const NAMED_WAREHOUSE_NOT_APPLIED_KEY: &str = "not_applied";
/// Plan metadata mapping what decided whether SQL unit tests run (`--no-tests`, `job <name>` or `target <name>`) to its value.
pub const RUN_TESTS_SOURCES_KEY: &str = "run_tests_sources";
/// Plan metadata mapping what decided whether the build creates functions (`--no-functions`, `job <name>`, `target <name>` or the project) to its value.
pub const BUILD_FUNCTIONS_SOURCES_KEY: &str = "build_functions_sources";
/// Plan metadata naming the functions `build_functions = false` leaves out of the build.
pub const FUNCTIONS_NOT_BUILT_KEY: &str = "functions_not_built";
/// Plan metadata mapping each named job whose own nodes run at most so many at once to that limit.
pub const JOB_CONCURRENCY_KEY: &str = "job_concurrency";
