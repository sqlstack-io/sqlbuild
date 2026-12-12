//! The commands that select audits by name and read past runs, those that build what they select, and why a frozen run reads no past runs.

/// The commands whose selectors select audits by name and read past runs.
pub(crate) const RUN_SELECTOR_COMMANDS: [&str; 5] = ["plan", "build", "test", "audit", "check"];

/// Why a frozen run's selection reads no past runs: the server resolved its run selectors when it froze it.
pub(crate) const FROZEN_SELECTION_READS_NO_RUNS: &str =
    "a frozen run reads no past runs; the server resolved its run selectors when it froze the run";

/// The commands that build what they select, or plan that build, so a clone job names nodes they must not build.
pub(crate) const BUILD_COMMANDS: [&str; 2] = ["build", "plan"];
