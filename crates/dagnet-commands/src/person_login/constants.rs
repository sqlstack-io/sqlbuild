pub(crate) const SECRET_BYTES: usize = 32;
pub(crate) const POLL_SECONDS: u64 = 1;
pub(crate) const LOGIN_SECONDS: u64 = 300;
pub(crate) const REQUEST_SECONDS: u64 = 15;
/// The login mode a server without sign-in for people reports.
pub(crate) const KEYS_ONLY_MODE: &str = "keys";

/// Runs `runs` reads a page while it filters, and the most pages it reads.
pub(super) const RUN_PAGE_SIZE: usize = 100;
pub(super) const RUN_PAGES: usize = 10;
/// Failed nodes whose error `runs show` reads.
pub(super) const NODE_ERRORS_SHOWN: usize = 10;
/// Output lines one read returns at most, as the server caps them.
pub(super) const OUTPUT_PAGE_ROWS: u32 = 2_000;
/// How long `logs --follow` waits before reading new lines.
pub(super) const FOLLOW_POLL_MILLIS: u64 = 1_000;

/// The commands that read runs and their output from the control server.
pub(crate) const RUNS_COMMAND: &str = "runs";
pub(crate) const LOGS_COMMAND: &str = "logs";
