//! Names and limits of the Python-free command path.

/// `type=` converters the native parse applies itself; any other needs Python.
pub(crate) const INT_CONVERTER: &str = "int";

pub(crate) const POSITIVE_INTEGER_CONVERTER: &str = "_positive_integer";

pub(crate) const POSITIVE_INTEGER_MESSAGE: &str = "value must be a positive integer";

pub(crate) const NO_COLOR_OPTION: &str = "--no-color";

pub(crate) const NO_COLOR_VARIABLE: &str = "NO_COLOR";

/// Set by CI systems; `sqb dev` then prints plain lines.
pub(crate) const CI_VARIABLE: &str = "CI";

/// Turns live progress off; `sqb dev` then prints plain lines.
pub(crate) const NO_PROGRESS_VARIABLE: &str = "SQLBUILD_NO_PROGRESS";
/// Names the terminal type; `dumb` cannot move the cursor.
pub(crate) const TERM_VARIABLE: &str = "TERM";
/// The `TERM` of a terminal without cursor movement.
pub(crate) const DUMB_TERMINAL: &str = "dumb";

pub(crate) const COLUMNS_VARIABLE: &str = "COLUMNS";

/// `shutil.get_terminal_size`'s fallback width.
pub(crate) const FALLBACK_COLUMNS: i64 = 80;
/// The height a screen assumes when the terminal does not say.
pub(crate) const FALLBACK_ROWS: usize = 24;
/// The code of a rejected project configuration, as `ProjectConfigError` reports it.
pub(crate) const CONFIG_ERROR_CODE: &str = "D001";

/// Variables that change where Python imports `sqlbuild` from.
pub(crate) const PYTHON_PATH_VARIABLES: [&str; 2] = ["PYTHONPATH", "PYTHONHOME"];

pub(crate) const PACKAGE_NAME: &str = "sqlbuild";

pub(crate) const PACKAGE_MARKER: &str = "__init__.py";

pub(crate) const PATH_FILE_EXTENSION: &str = "pth";

/// `.pth` lines that `site` executes instead of adding to the search path.
pub(crate) const PATH_FILE_IMPORT_PREFIXES: [&str; 2] = ["import ", "import\t"];

pub(crate) const PATH_FILE_COMMENT: char = '#';

#[cfg(not(windows))]
pub(crate) const LIBRARY_DIRECTORY: &str = "lib";

#[cfg(not(windows))]
pub(crate) const INTERPRETER_DIRECTORY_PREFIX: &str = "python3";

#[cfg(not(windows))]
pub(crate) const SITE_DIRECTORIES: [&str; 2] = ["site-packages", "dist-packages"];

#[cfg(windows)]
pub(crate) const WINDOWS_SITE_DIRECTORY: [&str; 2] = ["Lib", "site-packages"];

/// The packaged skill beneath the `sqlbuild` package directory.
pub(crate) const SKILLS_DIRECTORY: [&str; 3] = [".agents", "skills", "sqlbuild"];

/// The variable `Path.home()` reads first; without it `sqb` defers to Python's other lookups.
#[cfg(not(windows))]
pub(crate) const HOME_VARIABLE: &str = "HOME";

#[cfg(windows)]
pub(crate) const HOME_VARIABLE: &str = "USERPROFILE";

/// The command name compute logs record for a bare `sqb`.
pub(crate) const UNKNOWN_COMMAND: &str = "unknown";

/// The supported Python ISO grammar, independent of whether a Python process is started.
pub(crate) const COST_ISO_PYTHON_MINOR: u8 = 12;

pub(crate) const RUNNING_BUILD_STATUS: &str = "running";

/// Commands with no handler: observed, then successful.
pub(crate) const CLEAN_COMMAND: &str = "clean";

pub(crate) const INIT_COMMAND: &str = "init";

pub(crate) const SKILLS_COMMAND: &str = "skills";

pub(crate) const SERVER_COMMAND: &str = "server";

pub(crate) const SCHEDULER_COMMAND: &str = "scheduler";

pub(crate) const ADMIN_COMMAND: &str = "admin";

/// How long `sqb admin` opens its store in silence; a migration or a busy store takes longer.
pub(crate) const ADMIN_OPEN_NOTICE: std::time::Duration = std::time::Duration::from_secs(1);
/// Printed when opening the control store starts.
pub(crate) const OPENING_STORE: &str = "Opening control store...\n";
/// Printed when the control store is open.
pub(crate) const STORE_READY: &str = "Control store ready\n";
/// The first wait before opening an unreachable control store again; each retry doubles it up to `STORE_RETRY_MAX`.
pub(crate) const STORE_RETRY_FIRST: std::time::Duration = std::time::Duration::from_secs(1);
pub(crate) const STORE_RETRY_MAX: std::time::Duration = std::time::Duration::from_secs(30);
/// An admin command committed, and its result didn't reach stdout.
pub(crate) const ADMIN_DELIVERY_FAILED: &str =
    "Control administration result delivery failed; changes may already be committed\n";
/// How a table shows a value that is absent.
pub(crate) const NO_VALUE: &str = "-";

pub(crate) const RULES_COMMAND: &str = "rules";

pub(crate) const RULES_LIST_ACTION: &str = "list";

pub(crate) const RULES_SHOW_ACTION: &str = "show";

/// Project directories holding Python the command would import.
pub(crate) const EVENT_SINKS_DIRECTORY: &str = sqlbuild_core::constants::EVENT_SINKS_PATH;

pub(crate) const CUSTOM_RULES_DIRECTORY: &str = "rules";

pub(crate) const SKILL_FILES_HEADER: &str = "Updated SQLBuild skill files:\n";

pub(crate) const RULE_SELECTOR_REQUIRED: &str = "A rule code or family prefix is required";

/// `run_rules_command`'s exit status for a missing or unknown rule.
pub(crate) const RULES_USAGE_EXIT_CODE: i32 = 2;

/// The class Python's last-resort log handler names for a user error.
pub(crate) const USER_ERROR_CLASS: &str = "sqlbuild._native.CliUserError";

pub(crate) const INIT_FAILURE_PREFIX: &str = "sqb init: ";

/// A built-in rule's family is its code without the trailing three-digit number.
pub(crate) const FAMILY_SUFFIX_LENGTH: usize = 3;

/// `RuleSubject` values.
pub(crate) const MODEL_SUBJECT: &str = "model";

pub(crate) const PROJECT_SUBJECT: &str = "project";

/// Python `repr` of the built-in option defaults: `False` and `()`.
pub(crate) const FALSE_REPR: &str = "False";

pub(crate) const EMPTY_TUPLE_REPR: &str = "()";

/// The Python type name of each `allowed_qualifiers`-style table option item.
pub(crate) const DICT_TYPE_NAME: &str = "dict";

pub(crate) const UNKNOWN_RULE_PREFIX: &str = "Unknown rule: ";

/// The whitespace `int()` strips once other spaces are ASCII spaces.
pub(crate) const INT_ASCII_SPACES: &str = " \t\n\x0b\x0c\r";

pub(crate) const NEGATIVE_SIGN: char = '-';

pub(crate) const POSITIVE_SIGN: char = '+';

pub(crate) const ZERO_TEXT: &str = "0";

/// `sys.int_info.default_max_str_digits`: longer decimal text makes `int()` raise.
pub(crate) const PYTHON_INT_MAX_STR_DIGITS: usize = 4300;

pub(crate) const DIGIT_SEPARATOR: char = '_';

/// Where a loaded project configuration names its lifecycle sinks.
pub(crate) const LIFECYCLE_SINK_PATH: [&str; 3] = ["event_sinks", "lifecycle", "named"];

/// CPython's default buffer size for a piped stdout.
pub(crate) const PYTHON_STDOUT_BUFFER_SIZE: usize = 8192;

pub(crate) const BROKEN_PIPE_EXCEPTION: &str = "BrokenPipeError: [Errno 32] Broken pipe";

/// What Python prints when the final flush of a lost stdout fails, and the status it exits with.
pub(crate) const EXIT_FLUSH_FAILURE: &str =
    "Exception ignored in: <_io.TextIOWrapper name='<stdout>' mode='w' encoding='utf-8'>";

pub(crate) const EXIT_FLUSH_FAILURE_STATUS: i32 = 120;

pub(crate) const UNCAUGHT_EXCEPTION_STATUS: i32 = 1;

/// The largest answer a sensor's interpreter may send back.
pub(crate) const SENSOR_RESULT_BYTES: u64 = 1_048_576;

/// Read timeout, and the delay before retrying a failed page of an unfinished synchronization.
pub(crate) const METADATA_POLL_SECONDS: u64 = 30;
/// Lowercase fragments of connector messages for refused credentials or an expired login.
pub(crate) const AUTHENTICATION_FAILURE_MESSAGES: [&str; 11] = [
    "password authentication failed",
    "incorrect username or password",
    "authentication failed",
    "invalid credentials",
    "login failed for user",
    "390100",
    "390114",
    "authentication token has expired",
    "token has been expired or revoked",
    "reauthentication is needed",
    "invalid access token",
];
/// Fragments of connector and resolver messages for a warehouse the reader never reached, lowercase.
pub(crate) const UNREACHED_WAREHOUSE_MESSAGES: [&str; 9] = [
    "250001",
    "could not connect",
    "failed to lookup address",
    "name or service not known",
    "temporary failure in name resolution",
    "nodename nor servname",
    "connection refused",
    "network is unreachable",
    "no route to host",
];

/// Failed reads in a row, waiting twice as long after each, that stop a sync until one is requested.
pub(crate) const METADATA_FAILURE_LIMIT: u32 = 5;
/// The first wait before a page the server answered busy, or didn't answer in time, is sent again; each slow answer in a row doubles it.
pub(crate) const METADATA_BUSY_FIRST_WAIT: std::time::Duration = std::time::Duration::from_secs(5);
/// The longest wait between slow answers to the same page.
pub(crate) const METADATA_BUSY_LONGEST_WAIT: std::time::Duration =
    std::time::Duration::from_secs(60);
/// How long deliveries may meet a slow control server in a row, by server time, before the sync reports failing; any delivered page starts it again.
pub(crate) const METADATA_SLOW_SERVER_FAILING_AFTER: chrono::TimeDelta =
    chrono::TimeDelta::minutes(10);

/// Characters of a failed read's error that its health report carries.
pub(crate) const METADATA_ERROR_CHARS: usize = 500;

/// A metadata reader that ignores end of input this long after a synchronization is killed.
pub(crate) const METADATA_READER_CLOSE_SECONDS: u64 = 5;

/// How often a location asks git whether `HEAD` moved.
pub(crate) const LOCATION_COMMIT_CHECK_SECONDS: u64 = 2;

/// How often an idle location asks the server, never the warehouse, whether a run ended.
pub(crate) const METADATA_SYNC_CHECK_SECONDS: u64 = 5;

/// Full key-set reconciliation is independent of the incremental poll and overlap window.
pub(crate) const METADATA_RECONCILE_SECONDS: u32 = 300;

/// An idle location syncs at least this often, so a lost run or request signal cannot leave drift.
pub(crate) const METADATA_SAFETY_SYNC_SECONDS: u64 = 1800;

/// Overrides `[control] sync_at_least_every`; `--sync-at-least-every` overrides both.
pub(crate) const SAFETY_SYNC_ENV: &str = "SQLBUILD_CONTROL_SYNC_AT_LEAST_EVERY";
/// Overrides `[control] sync_retry_after`, the wait after a failed warehouse read.
pub(crate) const SYNC_RETRY_ENV: &str = "SQLBUILD_CONTROL_SYNC_RETRY_AFTER";
/// Overrides `[control] plan_slots`, how many plans a location runs at once.
pub(crate) const PLAN_SLOTS_ENV: &str = "SQLBUILD_CONTROL_PLAN_SLOTS";
/// Plans a location runs at once unless `[control] plan_slots` says otherwise.
pub(crate) const DEFAULT_PLAN_SLOTS: u32 = 4;

pub(crate) const METADATA_OVERLAP_SECONDS: i64 = 300;

/// A source-key cursor can repeat the last row's base64-encoded definition beside the records.
pub(crate) const METADATA_REPLY_BYTES: u64 =
    3 * sqlbuild_orchestration::api::constants::BODY_BYTES as u64;

/// Bound piped terminal input independently of the credential owner's password policy.
pub(crate) const PASSWORD_INPUT_BYTES: u64 = 4096;

/// The command a location runs to answer a plan request.
pub(crate) const PLAN_COMMAND: &str = "plan";

/// How much `sqb plan --json` output a location reads; model diffs over the server's cap are dropped.
pub(crate) const PLAN_OUTPUT_BYTES: usize =
    8 * sqlbuild_orchestration::platform::constants::PLAN_DOCUMENT_BYTES;

/// `sqb dev` names at most this many changed inputs per change event.
pub(crate) const CHANGED_PATHS_SHOWN: usize = 3;

/// Seconds a state-table or catalog page may take; its byte budget bounds the transfer.
pub(crate) const METADATA_PAGE_SECONDS: u64 = 120;

/// Seconds added to a statistics page's allowance for each relation it samples.
pub(crate) const STATISTICS_RELATION_SECONDS: u64 = 1;

/// The command behind the web UI's "Build what changed": `sqb build --changed` with the project's default options.
pub(crate) const CHANGED_BUILD_COMMAND: [&str; 2] = ["build", "--changed"];

/// How long an idle location waits between checks for named work; after work it checks at once.
pub(crate) const LOCATION_WORK_IDLE_POLL: std::time::Duration = std::time::Duration::from_secs(2);
/// How long a location waits to follow its change feed again after it failed, such as on a server without the feed.
pub(crate) const WORK_WAKE_RETRY: std::time::Duration = std::time::Duration::from_secs(30);

/// Finished plans a location keeps for identical requests; a newer generation or synced copy drops them.
pub(crate) const REUSED_PLANS: usize = 16;

/// The most bytes of plan text a location keeps for reuse; the oldest plans go first.
pub(crate) const REUSED_PLAN_BYTES: usize = 256 * 1024 * 1024;

/// How long a kept plan may answer a request: its windows and expiry follow the time it planned at.
pub(crate) const REUSED_PLAN_AGE: chrono::TimeDelta = chrono::TimeDelta::minutes(10);

/// What a location reports when `sqb plan` produced no plan.
pub(crate) const PLAN_NOT_PRODUCED: &str =
    "sqb plan did not produce a plan; see the location's log";

/// Return to the start of the line and erase it: a child's spinner may be drawn there.
pub(crate) const CLEAR_TERMINAL_LINE: &str = "\r\u{1b}[K";

/// The setting of `--changed`, which makes a plan read the synced copy's consumption.
pub(crate) const CHANGED_SETTING: &str = "changed";
/// A load's node kind; a plan request selects a load by its key, since its bare name selects nothing.
pub(crate) const LOAD_KIND: &str = "load";
/// An audit's node kind; a plan selects a frozen audit back with `audit:<name>`.
pub(crate) const AUDIT_KIND: &str = "audit";
/// A model sink's node kind, keyed `sink:<model>.<sink>`; a plan selects a sink without its model back by its key.
pub(crate) const SINK_KIND: &str = "sink";
/// A model's node kind; a model's name has no `.`, so a sink key's model is its name before the first one.
pub(crate) const MODEL_KIND: &str = "model";

/// What a second signal during worker shutdown prints before it kills the workers.
pub(crate) const FORCED_WORKER_STOP: &str =
    "Stopping now: killing the workers' process groups instead of waiting for them\n";

/// The command `sqb sensor` answers.
pub(crate) const SENSOR_COMMAND: &str = "sensor";
/// Exit status of a misused command, as for other usage errors.
pub(crate) const SENSOR_USAGE_EXIT: i32 = 2;
/// Exit status when the function failed, timed out, or there was nothing to call it with.
pub(crate) const SENSOR_FAILED_EXIT: i32 = 1;

/// The commands that read runs and their output from the control server.
pub(crate) const RUNS_COMMAND: &str = "runs";
pub(crate) const LOGS_COMMAND: &str = "logs";

/// The environment variable `sqb location republish` reads an API key from; never an argument.
pub(crate) const API_KEY_VARIABLE: &str = "SQLBUILD_API_KEY";
/// How long one `--wait` poll holds its response open, inside both clients' request timeouts.
pub(crate) const REPUBLISH_POLL_SECONDS: u64 = 10;
/// How long `sqb location republish --wait` waits unless told otherwise.
pub(crate) const REPUBLISH_TIMEOUT_SECONDS: u64 = 600;

/// How `sqb dev` hands its location the resolved folder of run output, which the watch leaves out.
pub(crate) const DEVELOPMENT_OUTPUT_FOLDER: &str =
    sqlbuild_core::constants::DEVELOPMENT_OUTPUT_FOLDER_ENV;
/// How `sqb dev` hands its location the SQLite control store file, which the watch leaves out.
pub(crate) const DEVELOPMENT_CONTROL_FILE: &str =
    sqlbuild_core::constants::DEVELOPMENT_CONTROL_FILE_ENV;

/// `sqb location health` while the newest location instance has not finished its first load.
pub(crate) const STARTING_EXIT_CODE: i32 = 3;

/// Failed generation lookups in a row, while the location still checks in, after which it reports a failed load.
pub(crate) const LOOKUP_FAILURES_REPORTED: u32 = 3;

/// The most characters of a failed load's error a location reports; the server refuses more.
pub(crate) const MAX_LOAD_ERROR_CHARS: usize = 4000;

/// How often a location asks each idle interpreter what its event sinks delivered.
pub(crate) const SINK_CHECK_SECONDS: u64 = 60;

/// How long an interpreter may take to say what its event sinks delivered.
pub(crate) const SINK_CHECK_TIMEOUT_SECONDS: u64 = 10;

/// When a location's first Recall delivery pass runs after it starts, once its first publication has had time to settle.
pub(crate) const RECALL_DELIVERY_FIRST_PASS: std::time::Duration =
    std::time::Duration::from_secs(30);
/// Time between a location's Recall delivery passes.
pub(crate) const RECALL_DELIVERY_INTERVAL: std::time::Duration =
    std::time::Duration::from_secs(5 * 60);
/// The largest delivery reply read; a report is a few hundred bytes.
pub(crate) const RECALL_DELIVERY_REPLY_BYTES: u64 = 64 * 1024;

/// The progress step a claimed plan reports while it reads the synced warehouse copy.
pub(crate) const READING_COPY_STEP: &str = "Reading the synced warehouse copy";
/// The progress step a claimed plan reports while the project interpreter plans.
pub(crate) const PLANNING_STEP: &str = "Planning in the project interpreter";
/// The progress step a claimed republish reports until the next compile takes it.
pub(crate) const REPUBLISH_WAITING_STEP: &str = "Waiting for the current compile";
/// The progress step a claimed republish reports while it compiles and publishes.
pub(crate) const REPUBLISH_COMPILING_STEP: &str = "Compiling and publishing";

/// The trigger changes that take `--cursor`, `--event`, and `--catch-up` or `--skip`, by their `kind`.
pub(crate) const SET_CURSOR_CHANGE: &str = "set_cursor";

pub(crate) const SKIP_EVENT_CHANGE: &str = "skip_event";

pub(crate) const ENABLE_CHANGE: &str = "enable";

pub(crate) const RESET_DEFAULT_CHANGE: &str = "reset_default";
/// The variable holding the control database URL unless `database_env` or `--database-env` names another.
pub(crate) const DEFAULT_CONTROL_DATABASE_VARIABLE: &str = "SQLBUILD_CONTROL_DATABASE_URL";
/// Added to the control database variable's name, the variable naming a file that holds the URL instead.
pub(crate) const CONTROL_URL_FILE_SUFFIX: &str = "_FILE";

/// Each worker's stack on runtimes that run the scheduler loop, whose debug launch path needs 1.7 MiB.
pub(crate) const SCHEDULER_THREAD_STACK: usize = 8 << 20;
