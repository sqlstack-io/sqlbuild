//! Limits and decision values of node state reads.

/// The longest reason a failing changed build reports, in characters.
pub const MAX_FAILING_REASON_CHARS: usize = 2_000;

/// Outcomes the sidebar counts as failing, as the check list marks them.
pub const FAILING_OUTCOMES: [&str; 3] = ["fail", "error", "warn"];

/// The state of a trigger an operator paused.
pub const PAUSED_TRIGGER: &str = "paused";
