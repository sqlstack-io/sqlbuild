//! The invocation's Recall session: started before the command runs and closed after it returns.

use crate::recall::main::effective_selection::effective_selection;
use crate::recall::main::escaped_text::escaped_text;
use crate::recall::main::write_stderr::write_stderr;
use crate::recall::models::InvocationRecall;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use dagnet_core::digest::main::sha256_hex::sha256_hex;
use dagnet_discovery::models::ConfigValue;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use sqlbuild_cli::dispatch::models::CommandFacts;
use sqlbuild_core::process_environment::constants::INVOCATION_CONTEXT_ENV;
use sqlbuild_host::entries::models::ExecutorHost;
use sqlbuild_orchestration::worker::models::WorkerClient;
use sqlbuild_recall::records::main::bounded_selection::bounded_selection;
use sqlbuild_recall::records::main::command_mode::command_mode;
use sqlbuild_recall::records::main::format_timestamp::format_timestamp;
use sqlbuild_recall::records::main::invocation_origin::invocation_origin;
use sqlbuild_recall::records::models::{InvocationContext, RowEnvelope};
use sqlbuild_recall::schema::main::create_database_statement::create_database_statement;
use sqlbuild_recall::schema::main::ddl_script::ddl_script;
use sqlbuild_recall::schema::main::render_script::render_script;
use sqlbuild_recall::schema::models::{DdlOptions, Dialect};
use sqlbuild_recall::settings::models::{RecallSettings, StoreLocation};
use sqlbuild_recall::store::main::observe_store_file::observe_store_file;
use sqlbuild_recall::store::main::quarantine_store::quarantine_store;
use sqlbuild_recall::store::main::store_location_problem::store_location_problem;
use sqlbuild_recall::store::models::QuarantineOutcome;
use sqlbuild_recall::writer::constants::DEFAULT_HEARTBEAT_INTERVAL_MS;
use sqlbuild_recall::writer::main::start_recall_session::start_recall_session;
use sqlbuild_recall::writer::models::{
    DeliverySummary, RecallSession, SessionConfig, SessionStore, SetupOutcome,
};

use crate::recall::_helpers::clickhouse_store::ClickHouseStoreOpener;
use crate::recall::_helpers::clickhouse_store::missing_database_reason;
use crate::recall::constants::DDL_NOTICE_PREFIX;
use crate::recall::constants::DEBUG_COMMAND;
use crate::recall::constants::GIT_DIRTY_ENVIRONMENT;
use crate::recall::constants::GIT_REVISION_ENVIRONMENT;
use crate::recall::constants::HEARTBEAT_ENVIRONMENT;
use crate::recall::constants::HOST_TOKEN_LENGTH;
use crate::recall::constants::LIVE_SINK_TIMEOUT_KEY;
use crate::recall::constants::LIVE_SINK_TIMEOUT_SECONDS;
use crate::recall::constants::MINIMUM_HEARTBEAT_SECONDS;
use crate::recall::constants::NO_CONNECTION_ATTRIBUTE;
use crate::recall::constants::NOTICE_INTERVAL_SECONDS;
use crate::recall::constants::QUARANTINE_START_WAIT_MS;
use crate::recall::models::ClickHouseLocation;
use dagnet_python::bindings::main::invocation_context::invocation_context;
use sqlbuild_python_base::native_host::main::host_entry::host_entry;
use sqlbuild_python_base::records::main::fields::field::field as native_field;

/// The text of an optional attribute value.
pub(crate) fn text_value(value: &Bound<'_, PyAny>) -> PyResult<Option<String>> {
    if value.is_none() {
        return Ok(None);
    }
    escaped_text(&value.str()?).map(Some)
}

fn attribute<'py>(args: &Bound<'py, PyAny>, name: &str) -> PyResult<Bound<'py, PyAny>> {
    args.getattr(name)
}

pub(crate) fn list_attribute(args: &Bound<'_, PyAny>, name: &str) -> PyResult<Vec<String>> {
    let value: Bound<'_, PyAny> = attribute(args, name)?;
    let mut items: Vec<String> = Vec::new();
    if value.is_none() {
        return Ok(items);
    }
    for item in value.try_iter()? {
        items.push(escaped_text(&item?.str()?)?);
    }
    Ok(items)
}

fn environment(name: &str) -> Option<String> {
    std::env::var_os(name).map(|value| value.to_string_lossy().into_owned())
}

/// `path`'s text when it exists; Recall metadata is best effort, so unreadable means unknown.
pub(crate) fn file_text(path: &Path) -> Option<String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Some(text),
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(_unreadable) => None,
    }
}

pub(crate) fn project_dir(args: &Bound<'_, PyAny>) -> PyResult<PathBuf> {
    let raw: PathBuf = match text_value(&args.getattr("project_dir")?)? {
        Some(directory) => PathBuf::from(directory),
        None => std::env::current_dir()?,
    };
    Ok(std::fs::canonicalize(&raw).unwrap_or(raw))
}

/// The repository directory a `.git` entry names: the directory itself, or the `gitdir:` a worktree's or submodule's `.git` file points to.
fn git_directory(entry: &Path) -> Option<PathBuf> {
    if entry.is_dir() {
        return Some(entry.to_path_buf());
    }
    let pointer: String = file_text(entry)?;
    let target: &str = pointer.trim().strip_prefix("gitdir:")?.trim();
    let target: PathBuf = PathBuf::from(target);
    let resolved: PathBuf = if target.is_absolute() {
        target
    } else {
        entry.parent()?.join(target)
    };
    resolved.is_dir().then_some(resolved)
}

/// The commit `HEAD` names, read from the repository files without running git; a worktree reads its refs from the common directory.
fn git_revision(project_dir: &Path) -> Option<String> {
    let git: PathBuf = project_dir
        .ancestors()
        .map(|directory| directory.join(".git"))
        .find(|candidate| candidate.exists())
        .and_then(|entry| git_directory(&entry))?;
    let common: PathBuf = file_text(&git.join("commondir"))
        .map_or_else(|| git.clone(), |relative| git.join(relative.trim()));
    let head: String = file_text(&git.join("HEAD"))?;
    let Some(reference) = head.trim().strip_prefix("ref: ") else {
        return Some(head.trim().to_owned());
    };
    for directory in [&git, &common] {
        if let Some(revision) = file_text(&directory.join(reference)) {
            return Some(revision.trim().to_owned());
        }
    }
    for directory in [&git, &common] {
        let Some(packed) = file_text(&directory.join("packed-refs")) else {
            continue;
        };
        let found = packed
            .lines()
            .filter_map(|line| line.split_once(' '))
            .find(|(_, name)| *name == reference);
        if let Some((revision, _)) = found {
            return Some(revision.to_owned());
        }
    }
    None
}

/// The revision a deployment sets in [`GIT_REVISION_ENVIRONMENT`], else the one the repository's files name.
fn recorded_git_revision(project_dir: &Path) -> Option<String> {
    environment(GIT_REVISION_ENVIRONMENT)
        .map(|revision| revision.trim().to_owned())
        .filter(|revision| !revision.is_empty())
        .or_else(|| git_revision(project_dir))
}

/// Whether the working tree had uncommitted changes, as a deployment sets it in [`GIT_DIRTY_ENVIRONMENT`]; unknown otherwise.
fn recorded_git_dirty() -> Option<bool> {
    match environment(GIT_DIRTY_ENVIRONMENT)?
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "1" | "true" | "yes" => Some(true),
        "0" | "false" | "no" => Some(false),
        _ => None,
    }
}

fn host_token() -> Option<String> {
    let name: String = file_text(Path::new("/etc/hostname"))
        .or_else(|| environment("COMPUTERNAME"))
        .or_else(|| environment("HOSTNAME"))?;
    Some(sha256_hex(name.trim().as_bytes())[..HOST_TOKEN_LENGTH].to_owned())
}

/// The orchestrator context as JSON, read from the environment once it is validated; an invalid one records none.
fn external_context(py: Python<'_>) -> PyResult<Option<String>> {
    let context: Bound<'_, PyAny> = match invocation_context(py, None) {
        Ok(context) => context,
        Err(error)
            if error.is_instance(py, &host_entry(py, ExecutorHost::OutputCaptureInputError)?) =>
        {
            return Ok(None);
        }
        Err(error) => return Err(error),
    };
    if !context.is_truthy()? {
        return Ok(None);
    }
    let Some(text) = environment(INVOCATION_CONTEXT_ENV) else {
        return Ok(None);
    };
    serde_json::from_str::<serde_json::Value>(&text)
        .map(|value| Some(value.to_string()))
        .map_err(|error| {
            PyValueError::new_err(format!(
                "{INVOCATION_CONTEXT_ENV} must contain valid JSON: {error}"
            ))
        })
}

fn heartbeat_interval() -> Duration {
    let default = Duration::from_millis(DEFAULT_HEARTBEAT_INTERVAL_MS);
    let Some(value) = environment(HEARTBEAT_ENVIRONMENT) else {
        return default;
    };
    match value.parse::<f64>() {
        Ok(seconds) if seconds.is_finite() && seconds >= MINIMUM_HEARTBEAT_SECONDS => {
            Duration::from_secs_f64(seconds)
        }
        Ok(_) | Err(_) => default,
    }
}

fn invocation_facts(
    py: Python<'_>,
    (args, facts): (&Bound<'_, PyAny>, &CommandFacts),
    (settings, project_dir): (&RecallSettings, &Path),
    (sqlbuild_version, run_settings): (&str, Option<&str>),
) -> PyResult<InvocationContext> {
    let fingerprint_source = format!(
        "{}\u{0}{}\u{0}{}",
        settings.project_adapter.as_deref().unwrap_or_default(),
        settings.destination_database.as_deref().unwrap_or_default(),
        settings.destination_schema.as_deref().unwrap_or_default()
    );
    let external_context: Option<String> = external_context(py)?;
    let (selectors, selector_files) = effective_selection(args)?;
    let selection_count: u64 = selectors.len() as u64;
    let (selection, selection_truncated) = bounded_selection(selectors);
    let no_connection: bool = facts.command.as_deref() == Some(DEBUG_COMMAND)
        && attribute(args, NO_CONNECTION_ATTRIBUTE)?.is_truthy()?;
    Ok(InvocationContext {
        origin: Some(invocation_origin(external_context.as_deref(), environment).to_owned()),
        command_mode: command_mode(facts.command.as_deref(), no_connection).map(str::to_owned),
        command: facts.command.clone(),
        subcommand: facts.subcommand.clone(),
        selection,
        selection_count: Some(selection_count),
        selection_truncated,
        selector_files,
        exclusion: list_attribute(args, "exclude")?,
        project_name: settings.project_name.clone(),
        project_dir_hash: Some(sha256_hex(project_dir.to_string_lossy().as_bytes())),
        target: settings.target.clone(),
        adapter: settings.project_adapter.clone(),
        destination_database: settings.destination_database.clone(),
        destination_schema: settings.destination_schema.clone(),
        destination_fingerprint: Some(sha256_hex(fingerprint_source.as_bytes())),
        sqlbuild_version: Some(sqlbuild_version.to_owned()),
        git_revision: recorded_git_revision(project_dir),
        git_dirty: recorded_git_dirty(),
        host_token: host_token(),
        pid: Some(std::process::id()),
        external_context,
        recall_filter_active: false,
        argv_digest: None,
        settings: run_settings
            .filter(|_| settings.record_settings)
            .map(str::to_owned),
        history_incomplete: false,
    })
}

/// Whether a notice for `store` is due, recording it best effort; a missing marker is due.
pub(crate) fn notice_due(project_dir: &Path, store: &str) -> bool {
    let directory: PathBuf = project_dir.join("target");
    let marker: PathBuf = directory.join(format!(
        "{DDL_NOTICE_PREFIX}{}",
        &sha256_hex(store.as_bytes())[..HOST_TOKEN_LENGTH]
    ));
    let modified: std::io::Result<SystemTime> =
        std::fs::metadata(&marker).and_then(|metadata| metadata.modified());
    if let Ok(modified) = modified
        && SystemTime::now()
            .duration_since(modified)
            .is_ok_and(|age| age < Duration::from_secs(NOTICE_INTERVAL_SECONDS))
    {
        return false;
    }
    drop(
        std::fs::create_dir_all(&directory)
            .and_then(|()| std::fs::write(&marker, format_timestamp(SystemTime::now()))),
    );
    true
}

fn target_phrase(settings: &RecallSettings) -> String {
    settings
        .target
        .as_deref()
        .map_or_else(String::new, |target| format!(" for target `{target}`"))
}

/// The DDL notice for an unwritable store, when one is due for it.
fn permission_notice(
    (settings, project_dir): (&RecallSettings, &Path),
    reason: &str,
    sqlbuild_version: &str,
) -> Option<String> {
    let (dialect, database, place): (Dialect, Option<String>, String) = match &settings.store {
        StoreLocation::Sqlite { path } => (Dialect::Sqlite, None, format!("at {}", path.display())),
        StoreLocation::ClickHouse { database, .. } => (
            Dialect::ClickHouse,
            Some(database.clone()),
            format!("in ClickHouse database `{database}`"),
        ),
        StoreLocation::Unsupported { .. } => return None,
    };
    if !notice_due(project_dir, &place) {
        return None;
    }
    let options = DdlOptions {
        database,
        retention_days: settings.retention_days,
        cluster: None,
        producer_version: sqlbuild_version.to_owned(),
    };
    let database_missing: bool = options
        .database
        .as_deref()
        .is_some_and(|database| reason.starts_with(&missing_database_reason(database)));
    let script: String = ddl_script(dialect, &options);
    let script: String = match create_database_statement(&options).filter(|_| database_missing) {
        Some(statement) => format!("{}\n{script}", render_script(&[statement])),
        None => script,
    };
    Some(format!(
        "Recall history is not being written{}: {reason}. An administrator can create the \
         store {place} with:\n\n{script}\n",
        target_phrase(settings),
    ))
}

fn unsupported_notice(
    (settings, project_dir): (&RecallSettings, &Path),
    (connection, adapter): (&str, &str),
) -> Option<String> {
    notice_due(project_dir, connection).then(|| {
        format!(
            "Recall history is not being written{}: connection `{connection}` uses adapter \
             `{adapter}`, which this version cannot store Recall history in.\n",
            target_phrase(settings)
        )
    })
}

/// Write `text` to stderr; a notice that cannot be written never changes the command's outcome.
pub(crate) fn notify(py: Python<'_>, text: Option<String>) {
    if let Some(text) = text {
        drop(write_stderr(py, &text));
    }
}

/// Move a store whose file is not a database aside before the command prints anything.
fn quarantined_notice(path: &Path) -> Option<String> {
    let Ok(Some(observed)) = observe_store_file(path) else {
        return None;
    };
    if !observed.header_foreign {
        return None;
    }
    let give_up: Instant = Instant::now() + Duration::from_millis(QUARANTINE_START_WAIT_MS);
    match quarantine_store(path, &observed, (give_up, SystemTime::now())) {
        Ok(QuarantineOutcome::Moved(moved)) => Some(format!(
            "Recall: {} was not a valid database; it was moved to {} and a fresh store was \
             started.\n",
            path.display(),
            moved.display()
        )),
        Ok(QuarantineOutcome::Kept | QuarantineOutcome::LockBusy) => None,
        Err(error) => Some(format!("Recall history is not being written: {error}.\n")),
    }
}

/// The ClickHouse store `settings` resolved, opened on the delivery thread.
fn clickhouse_opener(
    (settings, project_dir): (&RecallSettings, &Path),
    (config, database): (&[(String, ConfigValue)], &str),
    sqlbuild_version: &str,
) -> ClickHouseStoreOpener {
    ClickHouseStoreOpener {
        location: ClickHouseLocation::new(
            config,
            database,
            settings.retention_days,
            sqlbuild_version,
        ),
        retention_notice: notice_due,
        project_dir: project_dir.to_path_buf(),
        information: Mutex::default(),
    }
}

pub(crate) fn started_session(
    py: Python<'_>,
    (args, identity, facts): (&Bound<'_, PyAny>, &Bound<'_, PyAny>, &CommandFacts),
    (settings, project_dir, worker): (&RecallSettings, &Path, Option<WorkerClient>),
    (sqlbuild_version, run_settings): (&str, Option<&str>),
) -> PyResult<Option<Arc<RecallSession>>> {
    let store: SessionStore = match worker {
        Some(client) => match &settings.store {
            StoreLocation::ClickHouse {
                config, database, ..
            } => {
                let config: Vec<(String, ConfigValue)> = config
                    .iter()
                    .filter(|(key, _)| key != LIVE_SINK_TIMEOUT_KEY)
                    .cloned()
                    .chain([(
                        LIVE_SINK_TIMEOUT_KEY.to_owned(),
                        ConfigValue::Integer(LIVE_SINK_TIMEOUT_SECONDS),
                    )])
                    .collect();
                client.recall_store_with_sink(Arc::new(clickhouse_opener(
                    (settings, project_dir),
                    (&config, database),
                    sqlbuild_version,
                )))
            }
            _ => client.recall_store(),
        },
        None => match &settings.store {
            StoreLocation::Sqlite { path } => {
                notify(py, quarantined_notice(path));
                if let Some(reason) = store_location_problem(path) {
                    notify(
                        py,
                        permission_notice((settings, project_dir), &reason, sqlbuild_version),
                    );
                    return Ok(None);
                }
                SessionStore::Sqlite(path.clone())
            }
            StoreLocation::ClickHouse {
                config, database, ..
            } => SessionStore::Hosted(Arc::new(clickhouse_opener(
                (settings, project_dir),
                (config, database),
                sqlbuild_version,
            ))),
            StoreLocation::Unsupported {
                connection,
                adapter,
            } => {
                notify(
                    py,
                    unsupported_notice((settings, project_dir), (connection, adapter)),
                );
                return Ok(None);
            }
        },
    };
    let Some(invocation_id) = text_value(&native_field(identity, "invocation_id")?)? else {
        return Ok(None);
    };
    let context = invocation_facts(
        py,
        (args, facts),
        (settings, project_dir),
        (sqlbuild_version, run_settings),
    )?;
    let worker: bool = worker_invocation(args, facts)?;
    let session = start_recall_session(SessionConfig {
        store,
        maintenance_owner: format!(
            "{}:{}",
            context.host_token.as_deref().unwrap_or("host"),
            std::process::id()
        ),
        envelope: RowEnvelope {
            invocation_id,
            invocation_started_at: format_timestamp(SystemTime::now()),
            producer_version: sqlbuild_version.to_owned(),
        },
        context,
        retention_days: settings.retention_days,
        shutdown_timeout: Duration::from_millis(settings.shutdown_timeout_ms),
        diagnostics_min_severity: settings.diagnostics_min_severity.clone(),
        max_output_bytes: settings.max_output_bytes,
        heartbeat_interval: heartbeat_interval(),
        setup_budget: Duration::ZERO,
        maintenance: !worker,
        defer_context: true,
        heartbeats_after_context: worker,
        audit_evidence: settings.audit_evidence,
    });
    Ok(Some(Arc::new(session)))
}

pub(crate) fn worker_invocation(args: &Bound<'_, PyAny>, facts: &CommandFacts) -> PyResult<bool> {
    Ok(facts.command.as_deref() == Some("location")
        && attribute(args, "location_command")?
            .extract::<Option<String>>()?
            .as_deref()
            == Some("execute"))
}

pub(crate) fn worker_store(args: &Bound<'_, PyAny>) -> PyResult<WorkerClient> {
    let identity = (
        attribute(args, "location_run_id")?
            .extract::<String>()?
            .parse()
            .map_err(|_| PyValueError::new_err("run ID must be a UUID"))?,
        attribute(args, "location_claim_id")?
            .extract::<String>()?
            .parse()
            .map_err(|_| PyValueError::new_err("claim ID must be a UUID"))?,
    );
    let bearer = std::env::var("SQLBUILD_RUN_TOKEN")
        .map_err(|_| PyValueError::new_err("execute requires SQLBUILD_RUN_TOKEN"))?;
    let url = attribute(args, "location_server_url")?.extract::<String>()?;
    args.py().detach(|| {
        sqlbuild_orchestration::worker::main::connect_run_process::connect_run_process(
            &url, &bearer, identity,
        )
        .map_err(|error| PyValueError::new_err(error.to_string()))
    })
}

/// `notice` as one Recall line, or block when it already ends with a newline.
pub(crate) fn prefixed(notice: &str) -> String {
    if notice.ends_with('\n') {
        format!("Recall: {notice}")
    } else {
        format!("Recall: {notice}.\n")
    }
}

/// What Recall must tell the user about this run once delivery has finished.
pub(crate) fn closing_notices(
    recall: &InvocationRecall,
    session: &RecallSession,
    sqlbuild_version: &str,
) -> Vec<String> {
    let mut notices: Vec<String> = session
        .notices()
        .iter()
        .map(|notice| prefixed(notice))
        .collect();
    if let (Some(SetupOutcome::PermissionDenied { reason }), Some((settings, project_dir))) =
        (session.wait_for_setup(Duration::ZERO), &recall.settings)
    {
        notices.extend(permission_notice(
            (settings, project_dir),
            &reason,
            sqlbuild_version,
        ));
        return notices;
    }
    let summary: DeliverySummary = session.summary();
    let total = summary.total();
    if total.dropped > 0 || total.failed > 0 {
        let reason = summary
            .degraded_reason
            .as_deref()
            .map_or_else(String::new, |reason| format!(": {reason}"));
        notices.push(format!(
            "warning: Recall history for this run is incomplete ({} dropped, {} failed){reason}\n",
            total.dropped, total.failed
        ));
    }
    notices
}
