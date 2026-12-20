use sqlbuild_orchestration::warehouse_metadata::models::WarehouseHistoryKind;

use crate::argv::models::{TypeFailure, Value};
use crate::native_commands::errors::PythonNeeded;
use crate::native_commands::models::{CommandOutput, NativeCommand, RulesAction};

/// One converter applied to one command-line string.
pub(super) struct ConversionTestCase {
    pub(super) description: &'static str,
    pub(super) converter: &'static str,
    pub(super) text: &'static str,
    pub(super) expected_value: Result<Value, TypeFailure>,
    pub(super) expected_needs_python: bool,
}

/// One accepted command line, the native command it runs and its invocation services.
pub(super) struct DecisionTestCase {
    pub(super) description: &'static str,
    pub(super) argv: &'static [&'static str],
    pub(super) expected_command: Result<NativeCommand, PythonNeeded>,
    pub(super) expected_creates_project: bool,
}

/// One command line and whether its parse needs Python.
pub(super) struct ParseTestCase {
    pub(super) description: &'static str,
    pub(super) argv: &'static [&'static str],
    pub(super) expected_needs_python: bool,
}

/// One `--project-dir` string and the `pathlib.Path` it names.
pub(super) struct PathlibTestCase {
    pub(super) description: &'static str,
    pub(super) text: &'static str,
    pub(super) expected_path: &'static str,
}

/// A path beneath a real directory and what `Path.resolve()` makes of it.
pub(super) struct ResolveTestCase {
    pub(super) description: &'static str,
    pub(super) text: &'static str,
    pub(super) expected_parts: &'static [&'static str],
}

/// `sqb dev`'s run output folder from the project, a file written afterwards and whether the watch sees it.
pub(super) struct OutputWatchTestCase {
    pub(super) description: &'static str,
    pub(super) folder: Option<&'static str>,
    pub(super) written: &'static str,
    pub(super) expected_seen: bool,
}

/// Project directories and files, and whether an observed command can run without Python.
pub(super) struct ProjectFactsTestCase {
    pub(super) description: &'static str,
    pub(super) directories: &'static [&'static str],
    pub(super) files: &'static [(&'static str, &'static str)],
    pub(super) expected_native: bool,
}

pub(super) struct ProjectNameTestCase {
    pub(super) description: &'static str,
    pub(super) project_file: &'static str,
    pub(super) expected_name: Option<&'static str>,
}

/// One `rules` inspection over a project and the start of what it prints.
pub(super) struct RulesTestCase {
    pub(super) description: &'static str,
    pub(super) directories: &'static [&'static str],
    pub(super) project_file: &'static str,
    pub(super) action: RulesAction,
    pub(super) selector: Option<&'static str>,
    pub(super) json: bool,
    pub(super) expected_output: Result<(&'static str, i32), PythonNeeded>,
}

/// The printed start and exit status of a command's output, for comparison.
pub(super) fn output_start(output: &CommandOutput, length: usize) -> (String, i32) {
    (
        output.stdout.chars().take(length).collect(),
        output.exit_code,
    )
}

/// Bytes a reader no longer takes and what Python's stdout buffer makes of them.
pub(super) struct LostStdoutTestCase {
    pub(super) description: &'static str,
    pub(super) total: usize,
    pub(super) expected_lost: crate::native_commands::models::LostStdout,
}

/// A directory `init` meets once the project file exists, and the start of its error.
pub(super) struct InitFailureTestCase {
    pub(super) description: &'static str,
    pub(super) blocking_file: &'static str,
    pub(super) expected_stderr_start: &'static str,
    pub(super) expected_exit_code: i32,
}

/// The frozen settings of one plan request.
pub(super) struct PlanArgumentsTestCase {
    pub(super) description: &'static str,
    pub(super) settings: serde_json::Value,
    /// Whether the location refuses the settings instead of planning, and keeping, them.
    pub(super) expected_refused: bool,
}

/// The jobs a kept plan pinned, those a new request pins, and whether the kept plan answers it.
pub(super) struct PinnedReuseTestCase {
    pub(super) description: &'static str,
    pub(super) kept:
        std::collections::BTreeMap<String, sqlbuild_orchestration::runs::models::PinnedJob>,
    pub(super) asked:
        std::collections::BTreeMap<String, sqlbuild_orchestration::runs::models::PinnedJob>,
    /// The settings the kept and the new request's commands give.
    pub(super) given: (&'static [&'static str], &'static [&'static str]),
    pub(super) expected_reused: bool,
}

/// The frozen node keys a kept plan and a new request select behind the same node names, and whether the plan is reused.
pub(super) struct SelectionReuseTestCase {
    pub(super) description: &'static str,
    pub(super) kept: &'static [&'static str],
    pub(super) asked: &'static [&'static str],
    pub(super) expected_reused: bool,
}

/// A plan request's settings and pinned jobs' settings, and whether it reads the copy's consumption.
pub(super) struct PlanChangesTestCase {
    pub(super) description: &'static str,
    pub(super) settings: serde_json::Value,
    pub(super) job_settings: serde_json::Value,
    pub(super) expected_changes: bool,
}

/// One kept plan, then one request for a plan.
pub(super) struct PlanReuseTestCase {
    pub(super) description: &'static str,
    /// The kept plan's generation, copy version and whether it failed.
    pub(super) kept: (i64, &'static str, bool),
    /// The generation, copy version and selected names of the request.
    pub(super) asked: (i64, &'static str, &'static [&'static str]),
    /// How long after the kept plan started the request comes.
    pub(super) age: chrono::TimeDelta,
    /// The reused plan's timings, or `None` when the location plans again.
    pub(super) expected_timings: Option<serde_json::Value>,
}

/// Plans kept within a count and byte limit, maybe a plan of a newer copy, then one request.
pub(super) struct PlanReuseBoundTestCase {
    pub(super) description: &'static str,
    /// The most plans and bytes kept, and how many plans are kept first.
    pub(super) limits: (usize, usize, usize),
    pub(super) newer_copy: bool,
    /// The selected name and copy version of the request.
    pub(super) asked: (&'static str, &'static str),
    pub(super) expected_reused: bool,
}

/// One `sqb plan --json` output, whether it exited as a plan, and the first model the server receives.
pub(super) struct PlanDocumentTestCase {
    pub(super) description: &'static str,
    pub(super) output: Vec<u8>,
    pub(super) planned: bool,
    pub(super) expected_first_model: serde_json::Value,
    /// How many models' diffs travel beside the document, and the first one's query diff.
    pub(super) expected_diffs: (usize, Option<Vec<String>>),
}

/// One failed metadata read, whether it was a page-size failure, and the statistics page size afterwards.
pub(super) struct MetadataRetryTestCase {
    pub(super) description: &'static str,
    pub(super) page_size: bool,
    pub(super) failed_kind: WarehouseHistoryKind,
    pub(super) acknowledged_pages: usize,
    pub(super) expected_statistics_limit: usize,
}

/// Failed reads of one table (true when page-size) around a sync request, and what follows them.
pub(super) struct MetadataBackoffTestCase {
    pub(super) description: &'static str,
    pub(super) failures: Vec<bool>,
    pub(super) failures_after_request: Vec<bool>,
    pub(super) expected_waits: Vec<Option<u64>>,
    pub(super) expected_limit: usize,
    pub(super) expected_halted: bool,
    /// Whether the sync pages right after the request, and after the last failure.
    pub(super) expected_paging: (bool, bool),
}

/// A sync that applied a page and stopped at statistics on a server whose clock runs an hour ahead.
pub(super) struct StoppedPassTestCase {
    pub(super) description: &'static str,
    /// When the last run ended, in seconds after the stop by the server's clock.
    pub(super) run_ended_after_stop: i64,
    /// Whether it resumed, whether its pass restarts, and whether its completion plans what changed.
    pub(super) expected_outcome: (bool, bool, bool),
}

/// A sync stopped by failed reads, its safety interval and how soon the safety sync is due.
pub(super) struct SafetyResumeTestCase {
    pub(super) description: &'static str,
    pub(super) safety_seconds: u64,
    pub(super) due_in: std::time::Duration,
    /// History reads wake billed compute and the safety interval is the default.
    pub(super) billed: bool,
    /// A run ended after the sync stopped.
    pub(super) ran: bool,
    /// Whether it resumed and pages, the next failure's wait, and whether that stopped it again.
    pub(super) expected_outcome: (bool, bool, Option<std::time::Duration>, bool),
}

/// A completed state-table read, the later scan of the same table, and whether that scan may skip.
pub(super) struct UnchangedScanTestCase {
    pub(super) description: &'static str,
    pub(super) read_reconciled: bool,
    pub(super) read_delivered: bool,
    pub(super) read_incremental: bool,
    pub(super) rereads_without_token: usize,
    pub(super) scan_reconciles: bool,
    pub(super) mirror_holds_rows: bool,
    pub(super) expected_token: Option<&'static str>,
}

pub(super) struct SyncCoalescingTestCase {
    pub(super) description: &'static str,
    /// Sync requests that arrive while one sync is in progress, such as one per CLI build.
    pub(super) requests: usize,
    pub(super) run_ends_during_sync: bool,
    /// Seconds between safety syncs; `0` turns them off.
    pub(super) safety_seconds: u64,
    /// Seconds until the safety interval passes, set while the sync runs; `0` passes during it.
    pub(super) safety_due_after_seconds: u64,
    pub(super) expected_follow_ups: usize,
}

pub(super) struct SafetySyncSettingTestCase {
    pub(super) description: &'static str,
    pub(super) flag: Option<&'static str>,
    pub(super) environment: Option<&'static str>,
    pub(super) project: Option<u64>,
    pub(super) expected_seconds: Result<u64, &'static str>,
}

/// `SQLBUILD_CONTROL_SYNC_RETRY_AFTER` and `[control] sync_retry_after`, and the first retry wait they resolve to.
pub(super) struct SyncRetrySettingTestCase {
    pub(super) description: &'static str,
    pub(super) environment: Option<&'static str>,
    pub(super) project: Option<u64>,
    pub(super) expected_seconds: Result<u64, &'static str>,
}

/// A first retry wait, and the waits of failed reads that reached the warehouse until the sync stops.
pub(super) struct SyncRetryWaitsTestCase {
    pub(super) description: &'static str,
    pub(super) retry_seconds: u64,
    pub(super) expected_waits: Vec<Option<u64>>,
}

/// An idle location after one complete sync, and whether its safety interval makes a sync due.
pub(super) struct SafetySyncIdleTestCase {
    pub(super) description: &'static str,
    /// Seconds between safety syncs; `0` turns them off.
    pub(super) safety_seconds: u64,
    pub(super) safety_due_after_seconds: u64,
    pub(super) expected_sync_due: bool,
}

pub(crate) struct NewestVersionsTestCase {
    pub(crate) description: &'static str,
    pub(crate) kind: WarehouseHistoryKind,
    pub(crate) incremental: bool,
    pub(crate) server_limit: u16,
    pub(crate) expected_newest_versions: Option<u16>,
}

pub(crate) struct ReadFailureTestCase {
    pub(crate) description: &'static str,
    pub(crate) script: std::path::PathBuf,
    pub(crate) kind: WarehouseHistoryKind,
    pub(crate) expected: fn(&crate::native_commands::models::ReadFailure) -> bool,
    pub(crate) expected_line: &'static str,
}

pub(super) struct BilledDeferralTestCase {
    pub(super) description: &'static str,
    /// What the publication's connection check reports for the adapter.
    pub(super) wakes_compute: bool,
    /// Whether the sync stopped, whether it defers safety syncs, and whether one is due once its interval passed.
    pub(super) expected_outcome: (bool, bool, bool),
}

#[derive(Debug)]
pub(super) struct SyncCompletionTestCase {
    pub(super) description: &'static str,
    pub(super) acknowledged_scans: usize,
    pub(super) more_pages: bool,
    pub(super) failure: Option<sqlbuild_orchestration::platform::models::WarehouseSyncFailure>,
    pub(super) safety_seconds: u64,
    pub(super) reads_wake_compute: bool,
    pub(super) expected_next_in_seconds: Option<i64>,
}

#[derive(Debug)]
pub(super) struct ChangedBuildNodesTestCase {
    pub(super) description: &'static str,
    pub(super) document: serde_json::Value,
    /// Never built, loads, Python assets, changed and downstream.
    pub(super) expected_nodes: Result<[&'static [&'static str]; 5], &'static str>,
}

pub(super) struct LineResetTestCase {
    pub(super) description: &'static str,
    pub(super) shared: bool,
    pub(super) terminal: bool,
    pub(super) expected_reset: &'static [u8],
}

/// One turn of named work and how long the location waits before it checks for work again.
pub(super) struct WorkCheckTestCase {
    pub(super) description: &'static str,
    pub(super) claimed: bool,
    pub(super) sync: bool,
    pub(super) expected_wait: std::time::Duration,
}

/// One failed read after earlier failures in a row, on a warehouse whose reads may wake compute.
pub(crate) struct FailedReadHealthTestCase {
    pub(crate) description: &'static str,
    pub(crate) failure: crate::native_commands::models::ReadFailure,
    pub(crate) failures_before: usize,
    pub(crate) billed: bool,
    /// Shrinks, closed cause, reported error, whether the sync stops, and seconds to the announced next sync.
    pub(crate) expected_report: (
        bool,
        Option<sqlbuild_orchestration::platform::models::WarehouseReadFailure>,
        Option<&'static str>,
        bool,
        Option<i64>,
    ),
}

/// A table's progress line after a sync read it or found it unchanged.
pub(crate) struct ScanLineTestCase {
    pub(crate) description: &'static str,
    pub(crate) index: usize,
    pub(crate) scan_rows: u64,
    pub(crate) unchanged: bool,
    pub(crate) expected_prefix: &'static str,
}

/// A failed read after earlier smaller-page retries, and perhaps a delivered page: whether it only slows the sync.
pub(crate) struct SlowReadTestCase {
    pub(crate) description: &'static str,
    pub(crate) failure: crate::native_commands::models::ReadFailure,
    pub(crate) smaller_pages_before: u32,
    pub(crate) limit: usize,
    /// A page is delivered after those retries, before this read fails.
    pub(crate) delivered: bool,
    pub(crate) expected_slows: bool,
}

/// One page's read as the location's log writes it.
pub(crate) struct PageLineTestCase {
    pub(crate) description: &'static str,
    pub(crate) index: usize,
    pub(crate) rows: u64,
    pub(crate) bytes: u64,
    pub(crate) elapsed_millis: u64,
    pub(crate) expected_line: &'static str,
}

/// A row count as the progress lines write it.
pub(crate) struct RowsTextTestCase {
    pub(crate) description: &'static str,
    pub(crate) rows: u64,
    pub(crate) expected_text: &'static str,
}

/// A delivered or failed page's progress report at one kind of history.
pub(crate) struct SyncProgressTestCase {
    pub(crate) description: &'static str,
    pub(crate) index: usize,
    pub(crate) more_pages: bool,
    pub(crate) clean: bool,
    /// Position, kinds, rows and whether the sync completed.
    pub(crate) expected_progress: (u64, u64, u64, bool),
}

/// An idle location on a warehouse whose reads may wake compute, after a run or a request.
pub(crate) struct WakingIdleTestCase {
    pub(crate) description: &'static str,
    pub(crate) wakes: bool,
    pub(crate) run_ended: bool,
    pub(crate) requested: bool,
    pub(crate) expected_due: bool,
}

/// The options a changed build is frozen with.
pub(super) struct ChangedBuildSettingsTestCase {
    pub(super) description: &'static str,
    pub(super) expected_settings: serde_json::Value,
}

/// Completed syncs in order, each as (applied a page, plan reached the server), after a publication.
pub(super) struct ReplanTestCase {
    pub(super) description: &'static str,
    pub(super) syncs: Vec<(bool, bool)>,
    pub(super) expected_replans: Vec<bool>,
}

pub(crate) struct SkippedCountTestCase {
    pub(crate) description: &'static str,
    pub(crate) locations: usize,
    /// The count a read of the same kind in the first location reports after the skipped one's read.
    pub(crate) later_read: Option<u64>,
    pub(crate) expected_mirrored: Option<u64>,
}

/// A scan whose location clock runs ten minutes ahead of the server's.
pub(super) struct FastClockScanTestCase {
    pub(super) description: &'static str,
    /// Scans of the pass completed before the one whose id is checked.
    pub(super) scans_completed: usize,
    /// Whether a table altered a second after the page read is still described live.
    pub(super) expected_described_live: bool,
}

/// The token a quiet sync left before the location published again, and the token kept.
pub(super) struct RepublishTokenTestCase {
    pub(super) description: &'static str,
    /// The pause table's token and the last page the server took, as the previous sync left them.
    pub(super) previous: (Option<&'static str>, Option<&'static str>),
    /// The token and the last page taken the new sync starts with.
    pub(super) expected_outcome: (Option<&'static str>, Option<&'static str>),
}

pub(super) struct DynamicResumeTestCase {
    pub(super) description: &'static str,
    /// Whether the synchronization completed, and whether failed reads stopped it.
    pub(super) idle: bool,
    pub(super) halted: bool,
    /// The pause table token the location's last quiet pass left, before this sync finishes.
    pub(super) quiet_token: Option<&'static str>,
    /// The runtime's reply line to any request.
    pub(super) reply: &'static str,
    /// The request lines the runtime received, and whether the sync still holds its reader.
    pub(super) expected_requests: &'static [&'static str],
    pub(super) expected_reader_open: bool,
    /// The token the next sync sends for the location.
    pub(super) expected_quiet_token: Option<&'static str>,
}

/// Providers a health report shows missing secrets, and those `sqb dev` warns about.
pub(super) struct UnsetProviderSecretsTestCase {
    pub(super) description: &'static str,
    /// Each provider, whether the target allows it to miss secrets, and the variables it misses.
    pub(super) providers: Vec<(&'static str, bool, Vec<&'static str>)>,
    pub(super) expected_unset: Vec<(&'static str, Vec<&'static str>)>,
}

/// One admin result and what it prints without `--json`.
pub(crate) struct AdminTextTestCase {
    pub(crate) description: &'static str,
    pub(crate) done: crate::native_commands::models::AdminDone,
    pub(crate) expected_line: Option<&'static str>,
    pub(crate) expected_stdout: &'static str,
}

/// A publication after a first one, and the discover functions the location calls again.
pub(super) struct RediscoverTestCase {
    pub(super) description: &'static str,
    /// The Python files whose stamps changed since the last publication.
    pub(super) changed: &'static [&'static str],
    /// Whether `r` or the republish API asked to discover everything.
    pub(super) everything: bool,
    /// `None` when every function is called again.
    pub(super) expected_rediscover: Option<&'static [&'static str]>,
}

/// A `check_every` check that finds new items, and what the next publication reuses.
pub(super) struct DiscoveryCheckTestCase {
    pub(super) description: &'static str,
    pub(super) checked_ids: &'static [&'static str],
    pub(super) changed: bool,
    pub(super) expected_early_check: bool,
    pub(super) expected_republish: bool,
    pub(super) expected_ids: &'static [&'static str],
}

/// A failed compile between an edit or `r` and the next attempt, which must still discover it.
pub(super) struct FailedCompileDiscoveryTestCase {
    pub(super) description: &'static str,
    pub(super) edited_before_failure: &'static [&'static str],
    pub(super) edited_after_failure: &'static [&'static str],
    pub(super) everything: bool,
    /// Whether the failure came after discovery ran, so the runtime reported sets without files.
    pub(super) discovered_before_failing: bool,
    pub(super) expected_rediscover: Option<&'static [&'static str]>,
}

/// A second publication, and whether the location reports its discovered sets.
pub(super) struct DiscoveryReportTestCase {
    pub(super) description: &'static str,
    pub(super) had_sets: bool,
    pub(super) has_sets: bool,
    pub(super) expected_report: bool,
}

/// A `check_every` check that never answers, and when shutdown closes the compiler's requests.
#[cfg(unix)]
pub(super) struct CheckShutdownTestCase {
    pub(super) description: &'static str,
    pub(super) closes_after: std::time::Duration,
    pub(super) expected_within: std::time::Duration,
    pub(super) expected_compiler: bool,
}

#[cfg(unix)]
pub(super) struct CheckGraceTestCase {
    pub(super) description: &'static str,
    pub(super) script: &'static str,
    /// How many requests wait while the check runs.
    pub(super) waiting: usize,
    pub(super) expected_at_least: std::time::Duration,
    pub(super) expected_within: std::time::Duration,
    pub(super) expected_compiler: bool,
}

pub(crate) struct HealthExitTestCase {
    pub(crate) description: &'static str,
    pub(crate) state: sqlbuild_orchestration::platform::models::LocationState,
    pub(crate) allow_starting: bool,
    pub(crate) expected_code: i32,
}

pub(super) struct PublishingReportTestCase {
    pub(super) description: &'static str,
    pub(super) script: &'static str,
    pub(super) expected_publishing: &'static [i64],
}

pub(super) struct CrashedCheckTestCase {
    pub(super) description: &'static str,
    pub(super) script: &'static str,
    pub(super) expected_rediscovers: u64,
}

pub(super) struct ModelErrorsTestCase {
    pub(super) description: &'static str,
    pub(super) document: serde_json::Value,
    pub(super) expected_reason: Option<&'static str>,
}

pub(super) struct WorkRefusalsTestCase {
    pub(super) description: &'static str,
    /// One work request a second: refused for a reason, or accepted, as the location loop counts them.
    pub(super) requests: &'static [WorkRequestStep],
    /// Per request: `Some(0)` for a logged refusal, `Some(seconds)` for a logged recovery after that long, `None` when nothing is logged.
    pub(super) expected_logs: &'static [Option<u64>],
}

/// One work request as the location loop counts it, at the instant it was answered.
pub(super) type WorkRequestStep =
    fn(&mut crate::native_commands::models::WorkRefusals, tokio::time::Instant) -> Option<u64>;

pub(super) struct LookupFailuresTestCase {
    pub(super) description: &'static str,
    /// Each lookup: `failed` or `answered`, as the location loop calls them.
    pub(super) lookups:
        &'static [fn(&mut crate::native_commands::models::GenerationLookups) -> bool],
    pub(super) expected_reports: &'static [bool],
}

pub(super) struct LookupFailureHealthTestCase {
    pub(super) description: &'static str,
    pub(super) answered: Option<i64>,
    pub(super) expected_generation: i64,
}

pub(super) struct UnreachedReadsTestCase {
    pub(super) description: &'static str,
    pub(super) unreached: usize,
    pub(super) reached: usize,
    /// The waits of the unreached reads, then of the reads that reached the warehouse.
    pub(super) expected_waits: (Vec<Option<u64>>, Vec<Option<u64>>),
    pub(super) expected_halted: bool,
}

pub(super) struct ServerRecoveryTestCase {
    pub(super) description: &'static str,
    /// What the server answers in turn before it answers 200: a status, and the control database cause case its error body names.
    pub(super) answers: &'static [(u16, Option<&'static str>)],
    pub(super) attempts: usize,
    /// After each attempt: the seconds until the next one, rounded up, and whether the sync was failing.
    pub(super) expected_attempts: Vec<(u64, bool)>,
    /// Whether the page was delivered, and the recovery line the sync then printed.
    pub(super) expected_outcome: (bool, Option<&'static str>),
}

pub(super) struct SlowServerTestCase {
    pub(super) description: &'static str,
    /// What the server answers in turn before it answers 200: a status, and the control database cause case its error body names. A failed delivery takes two answers, the page's and its health report's.
    pub(super) answers: &'static [(u16, Option<&'static str>)],
    /// The deliveries, and the one before which the slow streak is set back by the failing period.
    pub(super) attempts: (usize, Option<usize>),
    /// After each attempt: the seconds until the next one, rounded up, and whether the sync was failing.
    pub(super) expected_attempts: Vec<(u64, bool)>,
    /// How often the page still pending was sent, `None` once delivered, and the error a failed delivery's health report then carries.
    pub(super) expected_outcome: (Option<u32>, Option<&'static str>),
}

/// A delivery's failure: no answer before the request timed out, no connection, or this HTTP status.
pub(super) struct SlowAnswerTestCase {
    pub(super) description: &'static str,
    pub(super) failure: fn() -> sqlbuild_orchestration::api::errors::ClientError,
    /// Whether it is a slow server, and how the reason the location logs begins.
    pub(super) expected_outcome: (bool, &'static str),
}

pub(super) struct RetriedReplanTestCase {
    pub(super) description: &'static str,
    /// What the server answers in turn before it answers 200 with nothing applied: a status, and the control database cause case its error body names. A failed delivery that is not busy takes two answers, the page's and its health report's.
    pub(super) answers: &'static [(u16, Option<&'static str>)],
    pub(super) attempts: usize,
    /// Whether the page was delivered, and whether the completed sync plans again.
    pub(super) expected_outcome: (bool, bool),
}

pub(super) struct SinkCheckTestCase {
    pub(super) description: &'static str,
    /// A shell script answering the sink requests in turn.
    pub(super) script: &'static str,
    /// Minutes that pass before each check.
    pub(super) minutes_passed: Vec<u64>,
    pub(super) expected_reports:
        Vec<Option<sqlbuild_orchestration::platform::models::LocationHealth>>,
}

pub(super) struct SinkReportTestCase {
    pub(super) description: &'static str,
    pub(super) script: &'static str,
    /// Whether the interpreter is kept, and how many reports the server got.
    pub(super) expected_outcome: (bool, usize),
}

/// An env file rewritten to `file` while a location interpreter runs, and whether its next compile restarts it.
pub(super) struct CompilerRestartTestCase {
    pub(super) description: &'static str,
    pub(super) file: &'static str,
    /// How many other reloads, such as the history reader's, install the file before the compile's own.
    pub(super) reloads_first: usize,
    pub(super) expected_restarted: bool,
    /// An inherited variable and the value it has afterwards.
    pub(super) expected_inherited: (&'static str, &'static str),
}

/// A test that runs in a fresh process, so its process-wide environment overlay is its own.
pub(super) struct FreshProcessTestCase {
    pub(super) description: &'static str,
    pub(super) fresh_process_test: &'static str,
    pub(super) expected_summary: &'static str,
}

/// The lines a location's interpreter writes for one plan request, and what reaches the location from them.
pub(super) struct PlanStepsTestCase {
    pub(super) description: &'static str,
    pub(super) script: &'static str,
    pub(super) expected_steps: Vec<&'static str>,
    pub(super) expected_error: Option<&'static str>,
}

/// The lines a group plan's interpreter writes, and the step the location reports after each.
pub(super) struct GroupStepsTestCase {
    pub(super) description: &'static str,
    pub(super) reported: Vec<serde_json::Value>,
    pub(super) expected_steps: Vec<&'static str>,
}

/// A location holding `runtimes` plan runtimes stops serving after one of its slots planned.
pub(super) struct HeldRuntimesTestCase {
    pub(super) description: &'static str,
    pub(super) runtimes: usize,
    /// Whether each runtime's channel is open while the location serves, then after it stops.
    pub(super) expected_open: (&'static [bool], &'static [bool]),
}

/// A group's members planned across runtimes, each reporting a step after it starts.
pub(super) struct MemberStepsTestCase {
    pub(super) description: &'static str,
    /// How many idle runtimes the group borrows besides its own.
    pub(super) idle: usize,
    /// The member numbers shown as each member starts, in order.
    pub(super) expected_started: &'static [usize],
}

/// A plan slot taking a runtime from a location's plan runtimes, then taking one again after runtimes come back.
pub(super) struct LendOrderTestCase {
    pub(super) description: &'static str,
    /// How many idle runtimes a group plan borrows while the slot holds its first.
    pub(super) group_borrows: usize,
    /// The slot of the runtime taken first and of the one taken again.
    pub(super) expected_slots: (usize, usize),
}

/// A group's members planned across its own runtime and the idle ones of the location's.
pub(super) struct SplitGroupPlanTestCase {
    pub(super) description: &'static str,
    /// The location's other plan runtimes, idle when the group plan starts.
    pub(super) idle: usize,
    pub(super) jobs: &'static [&'static str],
    pub(super) expected_planning_at_once: usize,
    /// Each step the plan reports, up to the member's job.
    pub(super) expected_steps: &'static [&'static str],
}

/// A 67-member group claimed while the location's other plan slots are polling for work or planning.
pub(super) struct ContendedGroupTestCase {
    pub(super) description: &'static str,
    /// The location's plan slots, the claiming slot's included.
    pub(super) slots: usize,
    /// The other slots planning other work throughout the group plan; the rest poll.
    pub(super) busy: usize,
    /// The member count of each call the group makes, smallest first.
    pub(super) expected_shares: &'static [usize],
}

/// A state table's rows before and after the warehouse changed, as a reconciling location reads them against a server holding the rows before.
pub(super) struct HashReconcileTestCase {
    pub(super) description: &'static str,
    pub(super) rows: usize,
    /// Rows at the start of the table the warehouse replaced with new events since the server mirrored it.
    pub(super) replaced: usize,
    /// The records sent, the history pages posted, the hashes named for removal, whether every page and removal named one scan the pages left incomplete, and the change token kept on the server.
    pub(super) expected_outcome: (usize, usize, usize, bool, Option<String>),
}

/// A location starting against a server that keeps `tokens`, or that knows no reconcile request at all.
pub(super) struct ScanTokenTestCase {
    pub(super) description: &'static str,
    /// The control server: a current one, or one older than the location.
    pub(super) server: FakeServer,
    /// The change tokens the server keeps for the location's state tables.
    pub(super) tokens: serde_json::Value,
    /// The reader's answer to the location's first read.
    pub(super) page: serde_json::Value,
    /// The change token the location's first read skips on, whether the sync stopped, and the history pages posted.
    pub(super) expected_outcome: (Option<String>, bool, usize),
}

/// One frozen selection and the names a plan of it selects.
pub(super) struct SelectedNamesTestCase {
    pub(super) description: &'static str,
    pub(super) selection: &'static [&'static str],
    pub(super) expected_names: &'static [&'static str],
}

/// A fake control server over what it holds and was sent.
pub(super) type FakeServer = fn(std::sync::Arc<std::sync::Mutex<FakeControl>>) -> axum::Router;

/// What a fake control server holds and was sent.
#[derive(Default)]
pub(super) struct FakeControl {
    pub(super) held: Vec<String>,
    pub(super) tokens: serde_json::Value,
    pub(super) requests: Vec<(String, serde_json::Value)>,
    /// The statuses it answers the history pages posted to it, in turn, before it takes them with 200; a 503 carries a busy control database.
    pub(super) page_answers: Vec<u16>,
}

pub(super) struct AcknowledgedPageTestCase {
    pub(super) description: &'static str,
    /// The statuses the server answers the first page's posts with before it takes it.
    pub(super) page_answers: &'static [u16],
    /// The history pages posted, as indexes of the pages read; whether every post of a page sent the same body; the reads' cursors, as the event each read starts after; and what a slow answer afterwards reports, with the time of the last page taken as `now` when it is within a minute.
    pub(super) expected_outcome: (Vec<usize>, bool, Vec<Option<String>>, &'static str),
}

/// A way of writing an executable script, and whether the thread calling it writes the script's bytes itself.
#[cfg(target_os = "linux")]
pub(super) struct ScriptWriterTestCase {
    pub(super) description: &'static str,
    pub(super) writer: fn(&std::path::Path, &str),
    /// Whether this thread passed the script's bytes to `write`, holding a write handle a parallel fork could inherit.
    pub(super) expected_written_here: bool,
}

/// A plan slot told its held copy is unchanged, after another slot replaced it or not.
pub(super) struct UnchangedCopyTestCase {
    pub(super) description: &'static str,
    /// The copies other slots held after it.
    pub(super) replaced_by: &'static [&'static str],
    /// The version the pinned copy reports and the version its file holds, or `None` when the slot reads the copy again.
    pub(super) expected_pinned: Option<(&'static str, &'static str)>,
}

pub(super) struct ConcurrentCopyTestCase {
    pub(super) description: &'static str,
    pub(super) consumption: [bool; 2],
    pub(super) expected_versions: [Option<&'static str>; 2],
}

/// Plan slots holding copies in turn while each one's plan still runs.
pub(super) struct CopiesReadTestCase {
    pub(super) description: &'static str,
    pub(super) versions: &'static [&'static str],
    /// The version each slot reports and the version its plan's file holds.
    pub(super) expected_read: &'static [(&'static str, &'static str)],
}

/// A group plan's interpreter answering with `script`, and the message each of the group's two members gets.
pub(super) struct GroupReplyTestCase {
    pub(super) description: &'static str,
    pub(super) script: &'static str,
    pub(super) expected_messages: [&'static str; 2],
}

/// A plan slot waiting for a runtime while the location's published version moves from 1 to `meanwhile`, then claiming a plan on version `claimed`.
pub(super) struct SlotWaitTestCase {
    pub(super) description: &'static str,
    pub(super) meanwhile: Option<i64>,
    pub(super) claimed: i64,
    /// The kind of outcome the slot reports for the plan.
    pub(super) expected_outcome: &'static str,
}

/// Idle plan slots of one location polling a server with no plan for them for `intervals` idle intervals and half of one more, with the location's files changing `changed_tenths` tenths of an interval in, if given.
pub(super) struct IdleSlotPollsTestCase {
    pub(super) description: &'static str,
    pub(super) slots: usize,
    pub(super) intervals: u32,
    pub(super) changed_tenths: Option<u32>,
    pub(super) expected_polls: usize,
}

/// A task run on the scheduler runtime and the bytes of stack it should write.
pub(super) struct SchedulerStackTestCase {
    pub(super) description: &'static str,
    pub(super) expected_written: usize,
}
