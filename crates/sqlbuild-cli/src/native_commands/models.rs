//! Python-free commands, the invocation facts they run with and what they print.

use sqlbuild_orchestration::platform::models::PublishedGeneration;
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;

use chrono::{DateTime, Utc};
use dagnet_auth::credentials::models::{CredentialScope, IssuedToken};
use sqlbuild_cache::project_snapshot::models::{PathStamp, SnapshotRules};
use sqlbuild_orchestration::authorization::models::{NewServiceAccount, ServiceAccountSummary};
use sqlbuild_orchestration::declarations::models::TriggerChange;
use sqlbuild_orchestration::platform::models::{
    LocationWorkRecord, LocationWorkRequest, WarehouseReadFailure,
};
use sqlbuild_orchestration::runs::models::{JobRunRequest, RerunRequest};
use sqlbuild_orchestration::sensors::models::SensorEventChoice;
use sqlbuild_orchestration::warehouse_metadata::constants::MAX_HISTORY_PAGE_RECORDS;
use sqlbuild_orchestration::warehouse_metadata::models::{
    MetadataBatch, StatisticsRead, WarehouseHistoryFailure, WarehouseHistoryKind,
    WarehouseHistoryPage, WarehouseStateLocation,
};
use uuid::{NoContext, Timestamp, Uuid};

use crate::argv::models::Namespace;
use crate::native_commands::constants::{
    METADATA_BUSY_FIRST_WAIT, METADATA_BUSY_LONGEST_WAIT, METADATA_FAILURE_LIMIT,
    METADATA_SLOW_SERVER_FAILING_AFTER,
};

/// Privileged local operations require direct ownership of the control database.
pub(crate) enum ControlAdmin {
    CreateLocation(String),
    CreatePrincipal(String),
    BootstrapUser(String),
    Token(TokenAdmin),
    SetPassword(Uuid, String),
    GrantAdmin(Uuid),
    RequestJobRun(JobRunRequest),
    Rerun(RerunRequest),
    RequestLocationWork(LocationWorkRequest),
    LocationWork(Uuid),
    CancelRun {
        event_id: Uuid,
        run_id: Uuid,
        reason: String,
        force: bool,
    },
    /// A lost run's warehouse statements confirmed stopped, clearing the nodes it blocks.
    ConfirmStopped {
        run_id: Uuid,
        reason: String,
    },
    ChangeTrigger {
        event_id: Uuid,
        trigger_id: Uuid,
        change: TriggerChange,
        reason: String,
    },
    ServiceAccount(ServiceAccountAdmin),
}

/// The location token commands.
#[derive(Debug)]
pub(crate) enum TokenAdmin {
    Issue(CredentialScope, DateTime<Utc>),
    Revoke(Uuid),
    /// The token to replace, and the minutes it keeps working.
    Rotate(Uuid, i64),
}

/// The service account commands, which name accounts rather than numbering them.
pub(crate) enum ServiceAccountAdmin {
    /// A new account, with the key read from `--key-from-env` when one is imported.
    Create {
        request: NewServiceAccount,
        key: Option<String>,
    },
    Rotate {
        name: String,
        overlap_minutes: i64,
    },
    SetDisabled {
        name: String,
        disabled: bool,
    },
    List,
}

/// What an admin command did or read; it may hold a secret, so it has no `Debug`.
pub(crate) enum AdminDone {
    Bootstrapped {
        id: Uuid,
        name: String,
    },
    LocationCreated {
        id: Uuid,
        name: String,
    },
    PrincipalCreated {
        id: Uuid,
        name: String,
    },
    PasswordSet {
        id: Uuid,
        name: String,
    },
    AdminGranted {
        id: Uuid,
        name: String,
    },
    TokenIssued {
        token: IssuedToken,
        location: String,
    },
    TokenRotated {
        replaced: Uuid,
        token: IssuedToken,
    },
    TokenRevoked {
        id: Uuid,
        revoked: bool,
    },
    RunQueued {
        run_id: Uuid,
        job: String,
        target: String,
        applied: bool,
    },
    RerunQueued {
        run_id: Uuid,
        source: Uuid,
        applied: bool,
    },
    CheckRequested {
        request_id: Uuid,
        location: String,
        target: String,
        applied: bool,
    },
    WorkRead {
        request_id: Uuid,
        record: Option<Box<LocationWorkRecord>>,
        now: DateTime<Utc>,
    },
    CancelRequested {
        event_id: Uuid,
        run_id: Uuid,
        applied: bool,
        forced: bool,
    },
    /// The nodes a confirmation cleared; `applied` is false when the run was already confirmed.
    StoppedConfirmed {
        run_id: Uuid,
        applied: bool,
        node_keys: BTreeSet<String>,
    },
    TriggerChanged {
        event_id: Uuid,
        trigger_id: Uuid,
        change: TriggerChange,
        applied: bool,
    },
    /// `key` is absent when the operator imported their own.
    AccountCreated {
        account: ServiceAccountSummary,
        key: Option<String>,
    },
    KeyRotated {
        account: ServiceAccountSummary,
        key: String,
    },
    AccountSwitched {
        account: ServiceAccountSummary,
        disabled: bool,
    },
    AccountsListed(Vec<ServiceAccountSummary>),
}

/// Parsing can finish an invocation before package discovery or any Python handoff.
#[derive(Debug)]
pub(crate) enum NativeParse {
    Exit(i32),
    Invocation {
        namespace: Namespace,
        use_color: bool,
    },
}

/// One turn of named work: its files, whether to sync, whether it claimed, and any republish owed.
#[derive(Debug, Default)]
pub(crate) struct LocationWorkTurn {
    pub(crate) files: Vec<std::path::PathBuf>,
    pub(crate) sync: bool,
    pub(crate) claimed: bool,
    pub(crate) republish: Option<PendingRepublish>,
}

/// A claimed republish: its result is reported after the next compile, before its lease ends; progress is reported until then.
#[derive(Debug)]
pub(crate) struct PendingRepublish {
    pub(crate) request_id: uuid::Uuid,
    pub(crate) claim_id: uuid::Uuid,
    pub(crate) deadline: tokio::time::Instant,
    pub(crate) pings: Option<sqlbuild_orchestration::platform::models::WorkProgressPings>,
}

/// What `sqb skills` installs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SkillsOptions {
    pub(crate) global_install: bool,
    pub(crate) targets: Vec<String>,
    pub(crate) force: bool,
}

/// Which `sqb rules` inspection runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RulesAction {
    List,
    Show,
}

/// What `sqb rules list|show` prints.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RulesOptions {
    pub(crate) action: RulesAction,
    pub(crate) selector: Option<String>,
    pub(crate) json: bool,
}

/// Raw `sqb cost` options; only a pending warehouse refresh needs the Python adapter edge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CostOptions {
    pub(crate) selector: String,
    pub(crate) limit: Option<i64>,
    pub(crate) no_limit: bool,
    pub(crate) sort: Option<String>,
    pub(crate) descending: bool,
    pub(crate) since: Option<String>,
    pub(crate) until: Option<String>,
    pub(crate) json: bool,
    pub(crate) json_path: Option<PathBuf>,
    pub(crate) no_color: bool,
}

/// A command that runs without Python.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NativeCommand {
    /// `clean` and a bare `sqb`: observed, with no handler to run.
    Nothing,
    Init,
    Skills(SkillsOptions),
    Rules(RulesOptions),
    Cost(CostOptions),
}

/// One parsed invocation `sqb` serves without Python.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NativeInvocation {
    pub(crate) command: NativeCommand,
    /// The parsed command name; `None` for a bare `sqb`.
    pub(crate) command_name: Option<String>,
    /// `--project-dir` as given.
    pub(crate) project_dir: Option<PathBuf>,
    pub(crate) target: Option<String>,
    pub(crate) creates_project: bool,
    pub(crate) maintains_skills: bool,
}

/// What a command printed and the status it ends with.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct CommandOutput {
    pub(crate) stdout: String,
    pub(crate) stderr: String,
    pub(crate) exit_code: i32,
}

/// Where the installed `sqlbuild` package keeps what the commands read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InstalledPackage {
    /// The packaged `.agents/skills/sqlbuild` directory.
    pub(crate) skills_root: PathBuf,
}

/// The directories one command runs against.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProjectLocation {
    /// `Path(--project-dir)`, or `Path.cwd()`, unresolved.
    pub(crate) given: PathBuf,
    /// `Path(--project-dir).resolve()`, or `Path.cwd()`.
    pub(crate) resolved: PathBuf,
}

/// A long-running location owns no control-store credentials or executable user objects.
#[derive(Debug)]
pub(crate) struct LocationServe {
    pub(crate) project_dir: PathBuf,
    pub(crate) server_url: String,
    pub(crate) location_id: uuid::Uuid,
    pub(crate) target: String,
    pub(crate) image_id: Option<String>,
    pub(crate) metadata_reconcile_seconds: u32,
    /// Seconds before a location's first Recall delivery pass and between its passes; `None` keeps the defaults.
    pub(crate) recall_delivery_seconds: Option<u64>,
    /// Seconds between safety syncs of an idle location; `0` turns them off.
    pub(crate) safety_sync_seconds: u64,
    /// Seconds before the first retry of a failed warehouse read; later retries wait twice as long.
    pub(crate) sync_retry_seconds: u64,
    /// `sqb dev` reads events on stdout and sends control lines on stdin.
    pub(crate) dev_events: bool,
    /// How many plans the location runs at once, each in its own interpreter.
    pub(crate) plan_slots: u32,
}

/// What `sqb dev` last asked its location: the foreground warehouse verdict and how many recompiles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct DevControlState {
    /// `None` until `sqb dev` reports its foreground connection; outside `sqb dev`, always connected.
    pub(crate) warehouse: Option<bool>,
    pub(crate) recompiles: u64,
    /// How many of those recompiles also call every discover function again, as `r` and the republish API do.
    pub(crate) rediscovers: u64,
}

/// Retained source observations survive compilation; warehouse exclusions never replace them.
#[derive(Debug)]
pub(crate) struct LocationWatch {
    pub(crate) rules: SnapshotRules,
    pub(crate) local_files: Vec<PathBuf>,
    /// `sqb dev`'s run output folder where it lies inside the project, left out with everything beneath it.
    pub(crate) output_folders: Vec<PathBuf>,
    pub(crate) observed: (Vec<PathStamp>, Option<String>),
    pub(crate) attempted: Option<(Vec<PathStamp>, Option<String>)>,
    pub(crate) changed_at: tokio::time::Instant,
    pub(crate) retry_at: Option<tokio::time::Instant>,
    /// Git commits matter to publication metadata, but asking git every tick spawns a process each time.
    pub(crate) commit_checked_at: tokio::time::Instant,
    /// Whether a generation has published, so the next publication's connection check is not the startup check.
    pub(crate) checked: bool,
    /// A claimed republish, owed the result of the next compile to finish.
    pub(crate) republish: Option<PendingRepublish>,
    /// The generation lookups, whose failures in a row become a reported failed load.
    pub(crate) lookups: GenerationLookups,
    /// The work requests the server refused in a row, logged once per distinct reason.
    pub(crate) refusals: WorkRefusals,
}

/// The published generation and the inputs it compiled, which plan slots plan against while those inputs stay current.
#[derive(Debug)]
pub(crate) struct PlanSlotInputs {
    pub(crate) generation: i64,
    pub(crate) rules: SnapshotRules,
    pub(crate) local_files: Vec<PathBuf>,
    pub(crate) output_folders: Vec<PathBuf>,
    pub(crate) observed: Vec<PathStamp>,
}

/// The plans a location's slots are working on; slots poll one at a time, so a slot names every plan the others hold, and they count refused polls together with the location's work loop, so a refusal is logged once for all of them. A poll that finds no plan stops every slot polling until `idle_until`, so idle slots poll as often together as one slot would, unless `wakes` says a plan was queued since.
#[derive(Debug, Default)]
pub(crate) struct PlanSlotClaims {
    pub(crate) polling: tokio::sync::Mutex<WorkRefusals>,
    pub(crate) held: std::sync::Mutex<Vec<Uuid>>,
    pub(crate) idle_until: std::sync::Mutex<Option<tokio::time::Instant>>,
    pub(crate) wakes: tokio::sync::watch::Sender<u64>,
}

/// A location's plan runtimes not planning right now, never more than its plan slots: a slot takes one before it claims a plan, and a group plan borrows the others while it plans. Kept highest slot first, so the lowest idle slot is taken first.
#[derive(Debug)]
pub(crate) struct PlanRuntimes {
    pub(crate) idle: std::sync::Mutex<Vec<PlanRuntime>>,
    pub(crate) returned: tokio::sync::Notify,
    /// How many runtimes the pool holds, lent or idle: the location's plan slots.
    pub(crate) slots: std::sync::atomic::AtomicUsize,
    /// How many of its runtimes plan slots hold while they poll for work, each back in a moment unless the slot claims a plan.
    pub(crate) polling: std::sync::atomic::AtomicUsize,
}

/// A plan slot's poll for work while it holds a runtime of `pool`, counted in its `polling` until this ends.
#[derive(Debug)]
pub(crate) struct PollingSlot<'a> {
    pub(crate) pool: &'a PlanRuntimes,
}

impl Drop for PollingSlot<'_> {
    fn drop(&mut self) {
        self.pool
            .polling
            .fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

/// One of a location's plan runtimes: its slot and the channel it plans from.
#[derive(Debug)]
pub(crate) struct PlanRuntime {
    pub(crate) slot: usize,
    pub(crate) requests: tokio::sync::mpsc::Sender<LocationRuntimeRequest>,
}

/// Runtimes taken from a location's [`PlanRuntimes`], which go back to it when this ends.
#[derive(Debug)]
pub(crate) struct LentRuntimes<'a> {
    pub(crate) pool: &'a PlanRuntimes,
    pub(crate) runtimes: Vec<PlanRuntime>,
}

impl Drop for LentRuntimes<'_> {
    fn drop(&mut self) {
        if self.runtimes.is_empty() {
            return;
        }
        let lent = std::mem::take(&mut self.runtimes);
        let mut idle = self
            .pool
            .idle
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        idle.extend(lent);
        idle.sort_unstable_by_key(|runtime| std::cmp::Reverse(runtime.slot));
        drop(idle);
        self.pool.returned.notify_waiters();
    }
}

/// A location's hold on its [`PlanRuntimes`]: when it ends, the pool lets go of every runtime, so each runtime's channel closes once no slot or group plan has it out, and its interpreter stops.
#[derive(Debug)]
pub(crate) struct HeldRuntimes<'a> {
    pub(crate) pool: &'a PlanRuntimes,
}

impl Drop for HeldRuntimes<'_> {
    fn drop(&mut self) {
        self.pool
            .idle
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
        self.pool
            .slots
            .store(0, std::sync::atomic::Ordering::SeqCst);
    }
}

/// What one compile published, for the watcher and any republish it owes.
#[derive(Debug)]
pub(crate) struct LoadedGeneration {
    pub(crate) refresh_at: Option<tokio::time::Instant>,
    pub(crate) state_locations:
        Vec<sqlbuild_orchestration::warehouse_metadata::models::WarehouseStateLocation>,
    pub(crate) secrets: crate::native_commands::types::GenerationSecrets,
    pub(crate) snapshot_id: uuid::Uuid,
}

/// A bounded supervisor request; dropping the reply cancels and reaps an active compiler.
#[derive(Debug)]
pub(crate) struct LocationCompileRequest {
    pub(crate) generation: i64,
    pub(crate) python_sources: Vec<PathStamp>,
    pub(crate) reply: tokio::sync::oneshot::Sender<Result<LocationLoad, String>>,
}

/// The runtime's reply to a generation: its publication, or the rule findings that failed its compile.
#[derive(Debug, serde::Deserialize)]
pub(crate) struct LocationLoad {
    pub(crate) published: Option<PublishedGeneration>,
    pub(crate) rules: Option<sqlbuild_orchestration::platform::models::LocationRuleFailure>,
    /// The discovered sets the compile used; empty in a project without discover functions.
    pub(crate) discovered: sqlbuild_orchestration::discovered_sets::types::DiscoveredSets,
    /// Each discover function's file, relative to the project.
    pub(crate) discover_files: std::collections::BTreeMap<String, String>,
    /// Why nothing was published, redacted; null after a publication or a rules failure.
    pub(crate) error: Option<String>,
}

/// A `{"plan": {"argv", "copy"}}` request for the runtime interpreter, answered with its reply.
#[derive(Debug)]
pub(crate) struct LocationPlanRequest {
    pub(crate) request: serde_json::Value,
    pub(crate) reply: tokio::sync::oneshot::Sender<Result<serde_json::Value, String>>,
    /// Where each `plan_progress` line the runtime writes before its reply goes: a step, or a group plan's member.
    pub(crate) progress: tokio::sync::mpsc::UnboundedSender<serde_json::Value>,
}

/// Work for the task that owns the warm runtime interpreter.
#[derive(Debug)]
pub(crate) enum LocationRuntimeRequest {
    Publish(LocationCompileRequest),
    Plan(LocationPlanRequest),
}

/// Only its owner (the compiler task or one metadata synchronization) uses this interpreter's stdio.
#[derive(Debug)]
pub(crate) struct LocationCompiler {
    pub(crate) child: tokio::process::Child,
    pub(crate) stdin: tokio::process::ChildStdin,
    pub(crate) stdout: tokio::io::BufReader<tokio::process::ChildStdout>,
    pub(crate) python_sources: Vec<PathStamp>,
    /// The environment the interpreter started with, the env file marker aside, sorted.
    pub(crate) environment: Vec<(std::ffi::OsString, std::ffi::OsString)>,
    /// What this interpreter's sinks had delivered at its last check.
    pub(crate) sinks: SinkTally,
}

/// An interpreter's sink totals at its last check, and when that was; `None` before the first.
#[derive(Debug, Default)]
pub(crate) struct SinkTally {
    pub(crate) totals: Vec<sqlbuild_orchestration::runs::models::SinkDelivery>,
    pub(crate) checked_at: Option<tokio::time::Instant>,
}

/// A delivered source page remains frozen until the API acknowledges it.
#[derive(Debug)]
pub(crate) struct LocationMetadataPage {
    pub(crate) batch: MetadataBatch,
    pub(crate) next_source_after: Option<Vec<Option<String>>>,
    /// Times this page was sent to the control server.
    pub(crate) deliveries: u32,
}

/// Only local retry and navigation state; the control store keeps no scan progress.
#[derive(Debug)]
pub(crate) struct LocationMetadataSync {
    pub(crate) locations: Vec<WarehouseStateLocation>,
    pub(crate) generation: i64,
    pub(crate) index: usize,
    pub(crate) scan_id: Uuid,
    pub(crate) source_after: Option<Vec<Option<String>>>,
    pub(crate) observed_since: Option<DateTime<Utc>>,
    pub(crate) watermark_loaded: bool,
    pub(crate) statistics: Option<StatisticsRead>,
    pub(crate) reconcile: bool,
    pub(crate) reconcile_at: tokio::time::Instant,
    pub(crate) reconcile_seconds: u32,
    pub(crate) limit: usize,
    /// Survives a failed statistics read's rewind through catalog, which resets `limit`.
    pub(crate) statistics_limit: usize,
    pub(crate) pending: Option<LocationMetadataPage>,
    pub(crate) next_at: tokio::time::Instant,
    /// Between synchronizations; the warehouse is read again only after a run ends.
    pub(crate) idle: bool,
    /// Server time when the current or last synchronization began; `None` before the first.
    pub(crate) cycle_started_at: Option<DateTime<Utc>>,
    /// Server time minus local time, measured as the last synchronization began.
    pub(crate) server_offset: chrono::Duration,
    /// Seconds between safety syncs; `0` turns them off.
    pub(crate) safety_seconds: u64,
    /// When an idle location syncs even though no run ended and nobody asked.
    pub(crate) safety_at: tokio::time::Instant,
    /// Seconds before the first retry of a failed read; later retries wait twice as long.
    pub(crate) retry_seconds: u64,
    /// Failed reads in a row that did not shrink the page; a delivered page resets it.
    pub(crate) failed_reads: u32,
    /// The failing streak, and the recovery after one.
    pub(crate) streak: SyncStreak,
    /// Failed reads in a row stopped the sync; it rests idle until a run, a request, a publish or a safety sync.
    pub(crate) halted: bool,
    /// Per scan index: the table's change token after its last complete read.
    pub(crate) change_tokens: HashMap<usize, ScanToken>,
    /// The token read before the current scan's first page, recorded once the scan completes.
    pub(crate) scan_token: Option<String>,
    /// Whether any page of the current scan delivered records.
    pub(crate) scan_delivered: bool,
    /// Catalog relations the current scan listed but couldn't read; the server keeps their mirrored rows.
    pub(crate) scan_skipped: Vec<String>,
    /// The server already mirrors rows of the current scan's table, per its watermark.
    pub(crate) mirror_holds_rows: bool,
    /// The record hashes the mirror of the current scan's table held when a reconciling read of a state table began; `None` outside one, so every record is sent.
    pub(crate) held_hashes: Option<std::collections::HashSet<String>>,
    /// The record hashes the current reconciling read has read so far.
    pub(crate) seen_hashes: std::collections::HashSet<String>,
    /// The change tokens the server keeps were asked for once since the location started.
    pub(crate) tokens_loaded: bool,
    /// One warm runtime interpreter and warehouse session serve every page of a synchronization.
    pub(crate) reader: Option<LocationCompiler>,
    /// The server's state-history limit, read as each synchronization begins; `None` before the first.
    pub(crate) state_history_versions: Option<u16>,
    /// Progress of the current synchronization, for its per-table lines and summary.
    pub(crate) progress: SyncProgress,
    /// The adapter's history reads start or wake billed compute, as the publication's connection check reports.
    pub(crate) reads_wake_compute: bool,
    /// The server applied a delivered page of the current synchronization, or a delivery failed after it may have committed part of a page, so the synced copy may have changed.
    pub(crate) applied: bool,
    /// The generation was published after the last plan of what changed, which waits for this sync.
    pub(crate) replan: bool,
    /// Per state location, the pause table's change token after a resume pass left no hold open.
    pub(crate) dynamic_quiet_tokens: std::collections::BTreeMap<WarehouseStateLocation, String>,
    /// The last page the control server took, and when by server time; `None` until one since the location started.
    pub(crate) last_taken: Option<(String, DateTime<Utc>)>,
}

/// Rows delivered and time taken by the current synchronization and its current table.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SyncProgress {
    pub(crate) sync_started: tokio::time::Instant,
    pub(crate) scan_started: tokio::time::Instant,
    pub(crate) sync_rows: u64,
    pub(crate) scan_rows: u64,
    /// The current table's change token showed it unchanged, so nothing was read.
    pub(crate) scan_unchanged: bool,
    /// Records the server mirrors of the current table, as it counted after the table's last page.
    pub(crate) scan_mirrored: Option<u64>,
}

impl SyncProgress {
    pub(crate) fn new() -> Self {
        let now = tokio::time::Instant::now();
        Self {
            sync_started: now,
            scan_started: now,
            sync_rows: 0,
            scan_rows: 0,
            scan_unchanged: false,
            scan_mirrored: None,
        }
    }
}

/// The metadata reader's answer to one read.
#[derive(Debug)]
pub(crate) enum MetadataReply {
    /// A page and the size of the reply that carried it, in bytes.
    Page(WarehouseHistoryPage, u64),
    /// Another process holds the warehouse file; nothing was read.
    Busy,
    /// The read failed and delivered nothing; never an empty table.
    Failed(WarehouseHistoryFailure),
}

/// Why a page was not read, with the detail printed to the location's log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ReadFailure {
    /// Another process holds the warehouse file; the sync waits, nothing failed.
    Busy,
    /// The metadata reader process did not start.
    ReaderStart(String),
    /// The reader did not connect, the read raised, or the reader broke off.
    Read(WarehouseHistoryFailure),
    /// The reader did not answer within this many seconds.
    TimedOut(u64),
}

impl ReadFailure {
    /// Whether a smaller page may succeed: a time-out, or a read too large for the reader's memory.
    pub(crate) fn page_size(&self) -> bool {
        match self {
            Self::Busy | Self::ReaderStart(_) => false,
            Self::Read(failure) => failure.page_size,
            Self::TimedOut(_) => true,
        }
    }

    /// Whether the reader never reached the warehouse, so no billed compute ran.
    pub(crate) fn unreached(&self) -> bool {
        let Self::Read(failure) = self else {
            return false;
        };
        let reason: String = failure.reason.to_ascii_lowercase();
        failure.connection
            || crate::native_commands::constants::UNREACHED_WAREHOUSE_MESSAGES
                .iter()
                .any(|fragment| reason.contains(fragment))
    }

    /// The closed cause a health report carries; a busy warehouse file is no failure.
    pub(crate) fn cause(&self) -> Option<WarehouseReadFailure> {
        match self {
            Self::Busy => None,
            Self::Read(_) if self.unreached() => Some(WarehouseReadFailure::Unreachable {}),
            Self::ReaderStart(_) | Self::Read(_) => Some(WarehouseReadFailure::ReadError {}),
            Self::TimedOut(seconds) => Some(WarehouseReadFailure::TimedOut { seconds: *seconds }),
        }
    }

    /// The failure in words for the location's log and, redacted, the health report.
    pub(crate) fn reason(&self) -> String {
        match self {
            Self::Busy => "another process holds the warehouse file".to_owned(),
            Self::ReaderStart(error) => format!("the metadata reader did not start: {error}"),
            Self::Read(failure) => failure.reason.trim().to_owned(),
            Self::TimedOut(seconds) => format!("no reply within {seconds} s"),
        }
    }
}

/// A table's change token after a complete read, and what that read proves about the mirror.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ScanToken {
    pub(crate) token: String,
    /// A complete reconciling read, so the mirror held exactly the table's rows.
    pub(crate) reconciled: bool,
    /// The read delivered rows or read on top of mirrored rows, so an empty mirror lost rows.
    pub(crate) delivered: bool,
    /// The server's newest count of this kind's mirror over every state location, which a skipped read repeats.
    pub(crate) mirrored: Option<u64>,
}

impl LocationMetadataSync {
    /// After a completed sync: whether what changed must be planned again; clears the reasons.
    pub(crate) fn take_replan(&mut self) -> bool {
        let replan = self.replan || self.applied;
        self.replan = false;
        self.applied = false;
        replan
    }

    /// After a plan `take_replan` asked for; one that did not reach the server waits for the next sync.
    pub(crate) fn planned(&mut self, reported: bool) {
        self.replan |= !reported;
    }

    /// A person asked for a sync: start one now when idle, or one more after the current one.
    pub(crate) fn request_sync(&mut self) {
        self.cycle_started_at = None;
        let backing_off = std::mem::take(&mut self.failed_reads) > 0;
        if backing_off || self.idle {
            self.next_at = tokio::time::Instant::now();
        }
    }

    /// Whether an idle location starts its one outstanding sync: first, requested, after a run, or safety.
    pub(crate) fn sync_due(&self, runs_ended_at: Option<DateTime<Utc>>) -> bool {
        let ran = match (self.cycle_started_at, runs_ended_at) {
            (None, _) => true,
            (Some(started_at), Some(ended_at)) => ended_at >= started_at,
            (Some(_), None) => false,
        };
        ran || (self.safety_seconds > 0
            && !self.defers_safety_sync()
            && tokio::time::Instant::now() >= self.safety_at)
    }

    /// Whether an idle location skips interval syncs because history reads wake billed compute.
    pub(crate) fn defers_safety_sync(&self) -> bool {
        self.reads_wake_compute
    }

    /// A scan id timed by the server's clock: a synced plan trusts a record as of its scan's start, never after a read.
    pub(crate) fn server_scan_id(&self) -> Uuid {
        let now: DateTime<Utc> = Utc::now() + self.server_offset;
        let seconds: u64 = u64::try_from(now.timestamp()).unwrap_or_default();
        Uuid::new_v7(Timestamp::from_unix(
            NoContext,
            seconds,
            now.timestamp_subsec_nanos(),
        ))
    }

    /// Start the sync `sync_due` asked for at server time `now`; a stopped sync restarts its pass with a fresh failure count.
    pub(crate) fn begin_sync(&mut self, now: DateTime<Utc>) {
        self.server_offset = now - Utc::now();
        self.scan_id = self.server_scan_id();
        if std::mem::take(&mut self.halted) {
            self.failed_reads = 0;
            self.index = 0;
            self.source_after = None;
            self.observed_since = None;
            self.watermark_loaded = false;
            self.statistics = None;
            self.limit = MAX_HISTORY_PAGE_RECORDS;
            self.scan_token = None;
            self.scan_delivered = false;
            self.scan_skipped.clear();
            self.held_hashes = None;
            self.seen_hashes.clear();
        } else {
            self.applied = false;
        }
        self.idle = false;
        self.progress = SyncProgress::new();
        self.cycle_started_at = Some(now);
        self.next_at = tokio::time::Instant::now();
    }

    /// Whether a failed read halves the page: it ran out of time or memory and the page holds more than one.
    pub(crate) fn shrinks(&self, page_size: bool) -> bool {
        let limit: usize = if self.kind() == WarehouseHistoryKind::Statistics {
            self.statistics_limit
        } else {
            self.limit
        };
        page_size && limit > 1
    }

    /// Whether a failed read stops the sync: it reached the warehouse, can't shrink the page and is the last allowed.
    pub(crate) fn halts(&self, (page_size, unreached): (bool, bool)) -> bool {
        !unreached && !self.shrinks(page_size) && self.failed_reads + 1 >= METADATA_FAILURE_LIMIT
    }

    /// Whether a failed read only slows the sync: a smaller page may succeed, and fewer than the failure limit have failed in a row.
    pub(crate) fn slows(&self, (page_size, unreached): (bool, bool)) -> bool {
        !unreached
            && self.shrinks(page_size)
            && self.streak.smaller_pages + 1 < METADATA_FAILURE_LIMIT
    }

    /// Start the failing streak at server time `now`, unless one is already running.
    pub(crate) fn note_failure(&mut self, now: DateTime<Utc>) {
        self.streak
            .failing_since
            .get_or_insert(now + self.server_offset);
        self.streak.recovering = None;
    }

    /// A page was delivered: the streak ends, and the pages caught up since are counted for the recovery line.
    pub(crate) fn note_delivered(&mut self) {
        if let Some(since) = self.streak.failing_since.take() {
            self.streak.recovering = Some((since, 0));
        }
        if let Some((_, pages)) = self.streak.recovering.as_mut() {
            *pages += 1;
        }
        self.streak.unreached_reads = 0;
        self.streak.smaller_pages = 0;
        self.streak.slow_server = None;
    }

    /// How long to wait before sending the same page again after the control server answered `reason` at `now` instead of taking it: 5 seconds, doubling to a minute, until slow answers have gone on for `METADATA_SLOW_SERVER_FAILING_AFTER`; then `None`, the sync fails from when they began, and the delivery fails as any other.
    pub(crate) fn wait_out_slow_server(
        &mut self,
        reason: String,
        now: DateTime<Utc>,
    ) -> Option<std::time::Duration> {
        let now = now + self.server_offset;
        let slow = self.streak.slow_server.get_or_insert(SlowServer {
            since: now,
            deliveries: 0,
            reason: String::new(),
        });
        slow.reason = reason;
        if now - slow.since >= METADATA_SLOW_SERVER_FAILING_AFTER {
            self.streak.failing_since.get_or_insert(slow.since);
            self.streak.recovering = None;
            return None;
        }
        let wait = METADATA_BUSY_FIRST_WAIT
            .saturating_mul(1 << slow.deliveries.min(6))
            .min(METADATA_BUSY_LONGEST_WAIT);
        slow.deliveries += 1;
        Some(wait)
    }

    /// While deliveries meet a slow control server, at `now`: for how long, what it last answered, and the last page it took and when.
    pub(crate) fn slow_server_reason(&self, now: DateTime<Utc>) -> Option<String> {
        self.streak.slow_server.as_ref().map(|slow| {
            let taken: String = self.last_taken.as_ref().map_or_else(
                || "it has taken no page since this location started".to_owned(),
                |(page, at)| {
                    format!(
                        "the last page it took was the {page}, at {}",
                        at.format("%Y-%m-%d %H:%M:%S UTC")
                    )
                },
            );
            format!(
                "the control server was too slow to answer for {} min: {}; {taken}",
                (now + self.server_offset - slow.since).num_minutes(),
                slow.reason
            )
        })
    }

    /// Once a sync completes after a failing streak, the line saying how long it failed and what it caught up.
    pub(crate) fn take_recovery_line(&mut self, now: DateTime<Utc>) -> Option<String> {
        let (since, pages) = self.streak.recovering.take()?;
        let minutes: i64 = ((now + self.server_offset) - since).num_minutes().max(0);
        let noun: &str = if pages == 1 { "page" } else { "pages" };
        Some(format!(
            "Run history sync recovered after {minutes} min; {pages} {noun} caught up.\n"
        ))
    }

    /// Record a failed read and return the wait, at most a minute; `None` once reads that reached the warehouse stop it.
    pub(crate) fn fail_read(
        &mut self,
        (page_size, unreached): (bool, bool),
    ) -> Option<std::time::Duration> {
        self.note_failure(Utc::now());
        let shrinks: bool = !unreached && self.shrinks(page_size);
        self.statistics = None;
        let statistics = self.kind() == WarehouseHistoryKind::Statistics;
        if statistics {
            self.index -= 1;
            self.source_after = None;
            self.scan_id = self.server_scan_id();
            self.observed_since = None;
            self.watermark_loaded = false;
        }
        let limit = if statistics {
            &mut self.statistics_limit
        } else {
            &mut self.limit
        };
        let seconds = if unreached {
            self.streak.unreached_reads += 1;
            self.retry_seconds << (self.streak.unreached_reads - 1).min(1)
        } else if shrinks {
            *limit /= 2;
            self.streak.smaller_pages += 1;
            self.retry_seconds
        } else {
            self.failed_reads += 1;
            if self.failed_reads >= METADATA_FAILURE_LIMIT {
                self.halt();
                return None;
            }
            self.retry_seconds << (self.failed_reads - 1).min(1)
        };
        let wait = std::time::Duration::from_secs(seconds);
        self.next_at = tokio::time::Instant::now() + wait;
        Some(wait)
    }

    /// Stop the synchronization; it rests idle until a run, a request, a publish or a safety sync.
    pub(crate) fn halt(&mut self) {
        self.halted = true;
        self.idle = true;
        self.cycle_started_at = Some(Utc::now() + self.server_offset);
        self.safety_at =
            tokio::time::Instant::now() + std::time::Duration::from_secs(self.safety_seconds);
    }

    /// A synchronization is mid-flight and its next page is due, so the loop need not wait a tick.
    pub(crate) fn paging(&self) -> bool {
        !self.idle && tokio::time::Instant::now() >= self.next_at
    }

    pub(crate) fn reconciling(&self) -> bool {
        self.kind() != WarehouseHistoryKind::Statistics
            && (self.reconcile || self.kind() == WarehouseHistoryKind::Catalog)
    }

    /// Skip a table unchanged since its recorded read, reporting the newest mirrored count of its kind again.
    pub(crate) fn skip_unchanged(&mut self) {
        self.progress.scan_unchanged = true;
        self.progress.scan_mirrored = self
            .change_tokens
            .get(&self.index)
            .and_then(|recorded| recorded.mirrored);
    }

    /// The recorded token a scan may skip on, given whether it reconciles and the mirror holds rows.
    pub(crate) fn unchanged_token(&self) -> Option<&str> {
        let recorded = self.change_tokens.get(&self.index)?;
        ((recorded.reconciled || !self.reconciling())
            && (self.mirror_holds_rows || !recorded.delivered))
            .then_some(recorded.token.as_str())
    }

    /// The newest versions a full read of builds or check results delivers; incremental reads take all.
    pub(crate) fn newest_versions(&self) -> Option<u16> {
        (self.observed_since.is_none()
            && matches!(
                self.kind(),
                WarehouseHistoryKind::Fingerprints | WarehouseHistoryKind::AuditResults
            ))
        .then_some(self.state_history_versions)
        .flatten()
    }

    pub(crate) fn kind(&self) -> WarehouseHistoryKind {
        WarehouseHistoryKind::ALL[self.index % WarehouseHistoryKind::ALL.len()]
    }

    pub(crate) fn location(&self) -> &WarehouseStateLocation {
        &self.locations[self.index / WarehouseHistoryKind::ALL.len()]
    }
}

/// What Python's buffered stdout does with output its reader no longer takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LostStdout {
    /// Kept until exit, whose failed flush Python reports with this exception and status 120.
    AtExit(String),
    /// Dropped by a failed flush; the command's own status stands.
    Dropped,
    /// Raised by the write: an uncaught exception, with this last line and status 1.
    Raised(String),
}

/// One plan's command line, its selected names, every setting its command gives, and whether it shows what changed.
#[derive(Debug)]
pub(crate) struct MemberInput {
    pub(crate) argv: Vec<String>,
    pub(crate) select: Vec<String>,
    pub(crate) given: BTreeSet<String>,
    pub(crate) consumption: bool,
}

/// What makes two plan requests identical once the generation and synced copy are the same.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PlanKey {
    /// The `sqb plan` arguments the location built from the request's settings.
    pub(crate) argv: Vec<String>,
    /// The node names the server froze from the request's selection.
    pub(crate) select: Vec<String>,
    /// The frozen node keys behind `select`, which decide the plan's excludes.
    pub(crate) selection: std::collections::BTreeSet<String>,
    /// Whether the plan read the copy's consumption.
    pub(crate) consumption: bool,
    /// The jobs the request pins, with the nodes and settings each gives.
    pub(crate) jobs:
        std::collections::BTreeMap<String, sqlbuild_orchestration::runs::models::PinnedJob>,
    /// The settings the request's command gives, which replace the pinned jobs' own.
    pub(crate) given: std::collections::BTreeSet<String>,
    /// The nodes earlier group members build, which the plan counts as built.
    pub(crate) upstream: std::collections::BTreeSet<String>,
}

/// One finished plan, kept as the JSON text of its document and of the diffs beside it.
#[derive(Debug)]
pub(crate) struct ReusedPlan {
    pub(crate) key: PlanKey,
    pub(crate) document: String,
    pub(crate) diffs: String,
    /// When the plan started, which its windows and expiry follow.
    pub(crate) planned_at: chrono::DateTime<chrono::Utc>,
}

/// The finished plans of one published generation and synced copy, oldest first, and their bytes.
#[derive(Debug)]
pub(crate) struct PlanReuse {
    pub(crate) generation: i64,
    pub(crate) version: String,
    pub(crate) plans: std::collections::VecDeque<std::sync::Arc<ReusedPlan>>,
    pub(crate) bytes: usize,
}

/// A plan the location may keep once its checks pass: its generation, copy, key and start time.
#[derive(Clone, Debug)]
pub(crate) struct PlanToKeep {
    pub(crate) generation: i64,
    pub(crate) version: String,
    pub(crate) key: PlanKey,
    pub(crate) planned_at: chrono::DateTime<chrono::Utc>,
}

/// The copy file the location last read, the mirror version it holds and whether it has consumption.
#[derive(Clone, Debug)]
pub(crate) struct HeldCopy {
    pub(crate) target: String,
    pub(crate) generation: i64,
    pub(crate) version: String,
    pub(crate) consumption: bool,
    pub(crate) path: PathBuf,
}

/// A plan's own link to the copy file it plans from, so every runtime planning for it reads that copy even after a newer one replaces the held file; the link goes when the plan ends.
#[derive(Debug)]
pub(crate) struct PinnedCopy {
    pub(crate) version: String,
    pub(crate) consumption: bool,
    pub(crate) path: PathBuf,
}

impl Drop for PinnedCopy {
    fn drop(&mut self) {
        drop(std::fs::remove_file(&self.path));
    }
}

/// SIGINT, SIGTERM and SIGHUP, listened for from the first request to stop until the process ends, so a second is never missed.
#[derive(Debug)]
pub(crate) struct ShutdownSignals {
    #[cfg(unix)]
    pub(crate) interrupt: tokio::signal::unix::Signal,
    #[cfg(unix)]
    pub(crate) terminate: tokio::signal::unix::Signal,
    #[cfg(unix)]
    pub(crate) hangup: tokio::signal::unix::Signal,
}

/// Where the events come from: a server through the saved session, or a local `sqb dev` store.
#[derive(Clone, Debug)]
pub(crate) enum EventSource {
    Server {
        origin: String,
        ca: Option<PathBuf>,
        location_id: uuid::Uuid,
    },
    Development {
        store_url: String,
    },
}

/// One trial: the sensor, the project and target its code runs for, and how the event is chosen.
#[derive(Clone, Debug)]
pub(crate) struct SensorTrialArguments {
    pub(crate) sensor: String,
    pub(crate) project_dir: PathBuf,
    pub(crate) target: String,
    pub(crate) choice: SensorEventChoice,
    pub(crate) source: EventSource,
}

/// Never prints an imported key, so a debug log can't leak it.
impl std::fmt::Debug for ServiceAccountAdmin {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Create { request, key } => formatter
                .debug_struct("Create")
                .field("request", request)
                .field("key", &key.as_ref().map(|_| "[redacted]"))
                .finish(),
            Self::Rotate {
                name,
                overlap_minutes,
            } => formatter
                .debug_struct("Rotate")
                .field("name", name)
                .field("overlap_minutes", overlap_minutes)
                .finish(),
            Self::SetDisabled { name, disabled } => formatter
                .debug_struct("SetDisabled")
                .field("name", name)
                .field("disabled", disabled)
                .finish(),
            Self::List => formatter.write_str("List"),
        }
    }
}

/// Who a republish is requested as; the key never appears in diagnostics. `Session` calls without credentials when nobody is signed in to `server`.
pub(crate) enum RepublishCaller {
    Key { server: String, key: String },
    Session { server: String, ca: Option<PathBuf> },
}

impl std::fmt::Debug for RepublishCaller {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Key { server, .. } => formatter
                .debug_struct("Key")
                .field("server", server)
                .finish_non_exhaustive(),
            Self::Session { server, ca } => formatter
                .debug_struct("Session")
                .field("server", server)
                .field("ca", ca)
                .finish(),
        }
    }
}

/// The location's generation lookups: the last generation it got, and how many failed in a row since. It reports a failed load once per streak, at `LOOKUP_FAILURES_REPORTED`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct GenerationLookups {
    failures: u32,
    last: Option<i64>,
}

impl GenerationLookups {
    /// Count one failed lookup; true for the one to report.
    pub(crate) fn failed(&mut self) -> bool {
        self.failures += 1;
        self.failures == crate::native_commands::constants::LOOKUP_FAILURES_REPORTED
    }

    /// A lookup answered with `generation`: the streak ends.
    pub(crate) fn answered(&mut self, generation: i64) {
        self.failures = 0;
        self.last = Some(generation);
    }

    /// The generation after the last one the location got, or the first: the one it can't load.
    pub(crate) fn next(self) -> i64 {
        self.last.map_or(1, |generation| generation + 1)
    }
}

/// The location's failed work requests in a row: a hash of the reason it last logged and when the streak began. It logs each new reason once, and the end of the streak once.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct WorkRefusals {
    reason: Option<u64>,
    since: Option<tokio::time::Instant>,
}

impl WorkRefusals {
    /// Count one failed request at `now` for `reason`; true when the reason differs from the one last logged.
    pub(crate) fn failed(&mut self, reason: &str, now: tokio::time::Instant) -> bool {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        reason.hash(&mut hasher);
        let reason: u64 = hasher.finish();
        self.since.get_or_insert(now);
        if self.reason == Some(reason) {
            return false;
        }
        self.reason = Some(reason);
        true
    }

    /// Count one accepted request at `now`; how long the streak it ends lasted, if one did.
    pub(crate) fn accepted(&mut self, now: tokio::time::Instant) -> Option<std::time::Duration> {
        self.reason = None;
        self.since.take().map(|since| now - since)
    }
}

/// The server's bound address while its standby answers there, until the control API takes it over.
#[derive(Debug)]
pub(crate) struct ApiStandby {
    /// The API's own handle on the bound socket.
    pub(crate) listener: tokio::net::TcpListener,
    /// Ends the standby, which finishes its open requests first.
    pub(crate) end: tokio::sync::oneshot::Sender<()>,
}

/// Deliveries in a row the control server was too slow to answer: since when by server time, how many, and the last answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SlowServer {
    pub(crate) since: DateTime<Utc>,
    pub(crate) deliveries: u32,
    pub(crate) reason: String,
}

/// A run-history sync's failing streak: since when, unreached reads, and the pages caught up after it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SyncStreak {
    /// Reads in a row that never reached the warehouse; they back off but never stop the sync.
    pub(crate) unreached_reads: u32,
    /// Reads in a row retried on a smaller page; the sync is slow, not failing, until they reach the failure limit.
    pub(crate) smaller_pages: u32,
    /// Deliveries in a row the control server answered busy or not in time; the sync waits, not failing, until they have gone on for `METADATA_SLOW_SERVER_FAILING_AFTER`.
    pub(crate) slow_server: Option<SlowServer>,
    /// The first failure of the streak, by server time; `None` while the sync works.
    pub(crate) failing_since: Option<DateTime<Utc>>,
    /// After a streak: when it began and the pages delivered since it ended, for the recovery line.
    pub(crate) recovering: Option<(DateTime<Utc>, u64)>,
}
