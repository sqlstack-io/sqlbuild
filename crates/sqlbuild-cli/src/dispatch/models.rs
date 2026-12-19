//! How one parsed `sqb` invocation becomes a call of its Python command handler.

/// The parsed values that select a route or reject the invocation before it runs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommandFacts {
    pub command: Option<String>,
    pub subcommand: Option<String>,
    pub json: bool,
    pub from_target: bool,
    pub contract_ready: bool,
    pub format_diff: bool,
    pub format_fix: bool,
    pub format_fixtures_only: bool,
    /// Whether `diff` compares raw queries rather than project models.
    pub raw_query_diff: bool,
    /// Whether `--ignore-audit-failures` is combined with `--no-audits`, which leaves nothing to ignore.
    pub ignores_failures_of_no_audits: bool,
}

/// Which invocation services run around a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvocationPolicy {
    /// `init`, `playground` and `dbt init` create a project, so nothing reads one first.
    pub creates_project: bool,
    /// Whether invocation lifecycle events and progress are published.
    pub observed: bool,
    /// Whether installed SQLBuild skills are checked for freshness first.
    pub maintains_skills: bool,
    /// Whether Recall records the invocation; `sqb recall` never records itself.
    pub recalled: bool,
    /// Whether compute logs capture the process streams; read-only `sqb recall` skips them.
    pub captured: bool,
}

/// What a failed command reports: its fallback error code and the debug log message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandFailure {
    /// `CliUserError` and `RulesError`.
    User,
    /// `LintError`.
    Lint,
    /// Expected discovery, configuration, audit and execution-limit failures.
    Command,
}

/// Lifecycle event export accounting of one sink at command exit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExporterLoss {
    pub exporter_name: String,
    pub dropped: u64,
    pub failed: u64,
}

/// Lifecycle event export accounting of every sink at command exit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportSummary {
    pub accepted: u64,
    pub dropped: u64,
    pub failed: u64,
    pub per_exporter: Vec<ExporterLoss>,
    /// Each sink provider whose teardown raised, with its error type.
    pub teardown_failures: Vec<String>,
}
