/// A followed run's repeated output reads are audited at most once per person, run and kind in this window, on each server.
pub const REPEATED_READ_AUDIT: std::time::Duration = std::time::Duration::from_secs(600);
/// Runs one statement looks up by ID: a full page of runs, well inside every store's bound-parameter limit.
pub const RUNS_PER_STATEMENT: usize = 1_000;
