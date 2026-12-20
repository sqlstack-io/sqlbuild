//! When a store's writer summary is logged, and how much of it.

/// A minute in which some control database writer waited this long for its turn is logged as a writer summary.
pub const CONTENDED_WRITER_WAIT: std::time::Duration = std::time::Duration::from_secs(1);
/// How often the server logs its writer summary while writers are contended.
pub const WRITER_SUMMARY_SECONDS: u64 = 60;
/// The operations a logged writer summary lists, those that waited and held longest.
pub const WRITER_SUMMARY_LOGGED_OPERATIONS: usize = 5;
