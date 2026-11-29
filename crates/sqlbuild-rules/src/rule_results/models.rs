//! One rules finding and the counts a rules result reports.

/// One rules finding; `path` is the project-relative POSIX path.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RuleFinding {
    pub code: String,
    pub path: String,
    pub line: i64,
    pub column: i64,
    pub message: String,
    pub remediation: String,
    pub unevaluated: bool,
    pub affected_rules: Vec<String>,
    pub fixable: bool,
}

/// The model, resource and cache counts of one rules result.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ResultCounts {
    pub evaluated_models: i64,
    pub unevaluated_resources: i64,
    pub cache_hits: i64,
    pub cache_misses: i64,
    /// How long `sqb rules run` took, reported in its JSON; `None` elsewhere.
    pub elapsed_ms: Option<i64>,
}

/// What `--verbose` adds under the rules phase: the slowest project rules and the built-in stages.
#[derive(Clone, Debug, Default)]
pub struct RulesBreakdown {
    /// Each project rule's code, name and CPU milliseconds.
    pub custom: Vec<(String, String, i64)>,
    /// Each built-in stage's name and milliseconds.
    pub stages: Vec<(String, i64)>,
}
