//! The commands that select audits by name and read past runs, and why a frozen run reads none.

/// The commands whose selectors select audits by name and read past runs.
pub(crate) const RUN_SELECTOR_COMMANDS: [&str; 5] = ["plan", "build", "test", "audit", "check"];

/// Why a frozen run's selection reads no past runs: the server resolved its run selectors when it froze it.
pub(crate) const FROZEN_SELECTION_READS_NO_RUNS: &str =
    "a frozen run reads no past runs; the server resolved its run selectors when it froze the run";
