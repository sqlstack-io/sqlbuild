//! The commands that select audits by name and read past runs, and those that build what they select.

/// The commands whose selectors select audits by name and read past runs.
pub(crate) const RUN_SELECTOR_COMMANDS: [&str; 5] = ["plan", "build", "test", "audit", "check"];

/// The commands that build what they select, or plan that build, so a clone job names nodes they must not build.
pub(crate) const BUILD_COMMANDS: [&str; 2] = ["build", "plan"];
