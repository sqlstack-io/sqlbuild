//! The `sqb` command table, parsed values and the outcome of one argv parse.

use dagnet_commands::argv::models::Stream;
use sqlbuild_core::dbt_cli::models::DbtParsedFlags;

/// The project directory and target as written, the command, and `sqb recall`'s backend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandProject {
    pub project_dir: Option<String>,
    pub target: Option<String>,
    pub command: Option<String>,
    /// `sqb recall --backend`, or its default, which every command's parse sets.
    pub recall_backend: Option<String>,
}

/// Why a `sqb dbt` execution parse stopped before producing flags.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DbtExecutionFailure {
    /// `-h` printed the help: `SystemExit` with this status.
    Exit(i64),
    /// `ArgumentParser.error`: the parser's `prog`, then the `ArgumentError` text.
    Argument(String),
    /// Strings before `--` that no declared flag consumed.
    Unrecognized(Vec<String>),
}

/// The writes of a `sqb dbt` execution parse, then its flags or why it stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DbtExecutionOutcome {
    pub writes: Vec<(Stream, String)>,
    pub parsed: Result<DbtParsedFlags, DbtExecutionFailure>,
}

/// One `CliNamespace` attribute default, rebuilt fresh for every namespace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NamespaceDefault {
    None,
    Bool(bool),
    Int(i64),
    Text(&'static str),
    /// A new empty `list`.
    EmptyList,
    /// A new empty `dict`.
    EmptyDict,
    /// `CompileLineageMode.FAST`.
    CompileLineageFast,
    /// `ColumnLineageMode.RICH`.
    ColumnLineageRich,
}
