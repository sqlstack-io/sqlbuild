//! Constants of named job settings.

/// Ends the options; job flags go before it so they are never read as selectors.
pub const OPTIONS_TERMINATOR: &str = "--";
/// The commands whose selections take the settings of the jobs they name.
pub const JOB_SETTING_COMMANDS: [&str; 2] = ["build", "plan"];
/// The command a location's plan preview runs, whose flags pinned jobs' build-wide settings become.
pub const PLAN_COMMAND: &str = "plan";
/// A SQL unit test's published kind; a frozen run selects it back with `test:<name>`.
pub const SQL_TEST_NODE_KIND: &str = "sql_test";
/// The published kinds of functions; a frozen run excludes those its nodes call but it did not freeze.
pub const FUNCTION_NODE_KINDS: [&str; 2] = ["udf", "table_fn"];
/// An audit's published kind; a frozen run selects it back with `audit:<name>`, its key's name without the target an attached audit adds.
pub const AUDIT_NODE_KIND: &str = "audit";
/// The selector prefix of a frozen audit.
pub const AUDIT_SELECTOR: &str = "audit:";
/// A load's published kind; a frozen run selects it back by its key, since its bare name selects nothing.
pub const LOAD_NODE_KIND: &str = "load";
/// A model sink's published key prefix; a frozen run selects a sink back by its key, since its bare name selects nothing.
pub const SINK_KEY_PREFIX: &str = "sink:";
/// The job setting, `[settings]` key and target key that turns building functions on or off.
pub const BUILD_FUNCTIONS_SETTING: &str = "build_functions";
/// Why a janitor job cannot be selected: it cleans up its whole target instead of building nodes.
pub const JANITOR_JOB_SELECTION: &str =
    "selects no nodes: it is a janitor job, which cleans up its whole target";
