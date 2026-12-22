//! What a location's warehouse sync reports: its progress lines, health reports and page sizes.

use chrono::{DateTime, Utc};
use dagnet_server::platform::models::LocationWorkPoll;
use sqlbuild_core::number_text::main::format_thousands::format_thousands;
use sqlbuild_orchestration::platform::models::{
    LocationHealth, LocationHealthReport, LocationWorkClient, WarehouseSyncFailure,
    WarehouseSyncProgress,
};
use sqlbuild_orchestration::warehouse_metadata::models::{
    WarehouseHistoryKind, WarehouseHistoryPage,
};
use tokio::time::Instant;
use uuid::Uuid;

use crate::native_commands::_helpers::command::terminal::write_output;
use crate::native_commands::_helpers::location::execution::{
    freeze_history_page, location_warning, stop_location_runtime,
};
use crate::native_commands::_helpers::location::health::sink_check;
use crate::native_commands::constants::{
    METADATA_ERROR_CHARS, METADATA_POLL_SECONDS, STATISTICS_RELATION_SECONDS,
};
use crate::native_commands::models::{LocationMetadataSync, ReadFailure};
use dagnet_commands::argv::models::Stream;
use dagnet_store::store::errors::ControlError;

/// One table's line as its scan completes, e.g. `Warehouse history 3/14: audit results, 1,204 rows in 0.8 s`.
pub(crate) fn scan_line(state: &LocationMetadataSync, scans: usize) -> String {
    let namespace = if state.locations.len() > 1 {
        let location = state.location();
        match &location.database {
            Some(database) => format!(" in {database}.{}", location.schema),
            None => format!(" in {}", location.schema),
        }
    } else {
        String::new()
    };
    let read = if state.progress.scan_unchanged {
        "unchanged".to_owned()
    } else {
        rows_text(state.progress.scan_rows)
    };
    format!(
        "Warehouse history {}/{scans}: {}{namespace}, {read} in {:.1} s\n",
        state.index + 1,
        state.kind().as_str().replace('_', " "),
        state.progress.scan_started.elapsed().as_secs_f64()
    )
}

/// One page's read in the location's log, e.g. `Warehouse history page: fingerprints, 2,000 rows, 1,840 KB in 3.2 s`.
pub(crate) fn page_line(
    state: &LocationMetadataSync,
    (rows, bytes): (u64, u64),
    elapsed: std::time::Duration,
) -> String {
    format!(
        "Warehouse history page: {}, {}, {} KB in {:.1} s\n",
        state.kind().as_str().replace('_', " "),
        rows_text(rows),
        format_thousands(i128::from(bytes.div_ceil(1000))),
        elapsed.as_secs_f64()
    )
}

/// Where a sync has got to; a clean report of the last table's last page completes it.
pub(crate) fn sync_progress(state: &LocationMetadataSync, clean: bool) -> WarehouseSyncProgress {
    let kinds = (state.locations.len() * WarehouseHistoryKind::ALL.len()) as u64;
    let page = state.pending.as_ref();
    let rows = state.progress.sync_rows
        + state.progress.scan_rows
        + page.map_or(0, |page| page.batch.records.len() as u64);
    let scan_done = page.is_none_or(|page| page.next_source_after.is_none());
    WarehouseSyncProgress {
        position: state.index as u64 + 1,
        kinds,
        rows,
        elapsed_millis: state.progress.sync_started.elapsed().as_millis() as u64,
        completed: clean && scan_done && state.index as u64 + 1 == kinds,
        halted: state.halted,
    }
}

/// A row count with thousands separators, e.g. `31,204 rows`.
pub(crate) fn rows_text(rows: u64) -> String {
    format!(
        "{} {}",
        format_thousands(i128::from(rows)),
        if rows == 1 { "row" } else { "rows" }
    )
}

/// When the next safety sync is due once this report's clean page completes the sync; `None` without a timed one.
pub(crate) fn completed_sync_next_at(
    state: &LocationMetadataSync,
    clean: bool,
    now: DateTime<Utc>,
) -> Option<DateTime<Utc>> {
    let completes = sync_progress(state, clean).completed;
    completes.then(|| safety_sync_at(state, now)).flatten()
}

/// When a timed safety sync follows from `now`, under the same rules as `completed_sync_next_at`; an interval too large to add never comes due.
pub(crate) fn safety_sync_at(
    state: &LocationMetadataSync,
    now: DateTime<Utc>,
) -> Option<DateTime<Utc>> {
    if state.safety_seconds == 0 || state.defers_safety_sync() {
        return None;
    }
    let seconds: i64 = match i64::try_from(state.safety_seconds) {
        Ok(seconds) => seconds,
        Err(_beyond_range) => return None,
    };
    now.checked_add_signed(chrono::Duration::try_seconds(seconds)?)
}

/// A page's health report: a failed read adds its cause, redacted error, page size and whether it stops the sync.
pub(crate) fn metadata_health_of(
    state: &LocationMetadataSync,
    (started, failure, read): (
        Instant,
        Option<WarehouseSyncFailure>,
        Option<(&ReadFailure, bool)>,
    ),
    now: DateTime<Utc>,
) -> LocationHealth {
    let halted: bool = read.is_some_and(|(_, halts)| halts);
    let clean: bool = failure.is_none() && read.is_none();
    let next_sync_at = if halted {
        safety_sync_at(state, now)
    } else {
        completed_sync_next_at(state, clean, now)
    };
    let read_failure = read.and_then(|(read, _)| read.cause());
    let waits: u64 = state
        .next_at
        .saturating_duration_since(Instant::now())
        .as_secs();
    let retry_at = (failure.is_some_and(|failure| failure != WarehouseSyncFailure::Busy)
        && !halted)
        .then(|| (now + chrono::TimeDelta::seconds(waits as i64), waits));
    LocationHealth::WarehouseSync {
        generation: state.generation,
        location: state.location().clone(),
        table: state.kind(),
        failure,
        records_sent: state
            .pending
            .as_ref()
            .map_or(0, |page| page.batch.records.len()) as u64,
        elapsed_millis: started.elapsed().as_millis() as u64,
        page_limit: read_failure.map(|_| page_limit(state) as u64),
        read_failure,
        error: read
            .filter(|(read, _)| read.cause().is_some())
            .map(|(read, _)| read.reason())
            .or_else(|| {
                (failure == Some(WarehouseSyncFailure::Delivery))
                    .then(|| state.slow_server_reason(now))
                    .flatten()
            })
            .map(|reason| reason.chars().take(METADATA_ERROR_CHARS).collect()),
        progress: Some(WarehouseSyncProgress {
            halted,
            ..sync_progress(state, clean)
        }),
        next_sync_at,
        mirrored_records: state.progress.scan_mirrored,
        failing_since: state.streak.failing_since.filter(|_| failure.is_some()),
        retry_at: retry_at.map(|(at, _)| at),
        retry_seconds: retry_at.map(|(_, seconds)| seconds),
    }
}

/// Send `metadata_health_of` for this page; a failed report is logged, never fatal.
pub(crate) async fn report_metadata_health(
    state: &LocationMetadataSync,
    (client, poll): (&LocationWorkClient, &LocationWorkPoll),
    (started, failure, read): (
        Instant,
        Option<WarehouseSyncFailure>,
        Option<(&ReadFailure, bool)>,
    ),
) {
    let report = LocationHealthReport {
        event_id: Uuid::now_v7(),
        session_id: poll.session_id,
        target: poll.target.clone(),
        health: metadata_health_of(state, (started, failure, read), Utc::now()),
    };
    if let Err(error) = client.report_health(&report).await {
        drop(write_output(&[(
            Stream::Stderr,
            &format!("Warehouse synchronization health report failed: {error}\n"),
        )]));
    }
}

/// Operational cost is elapsed IO time, not an estimate of warehouse billing.
pub(crate) async fn metadata_health(
    state: &LocationMetadataSync,
    (client, poll): (&LocationWorkClient, &LocationWorkPoll),
    (started, failure): (Instant, Option<WarehouseSyncFailure>),
) {
    report_metadata_health(state, (client, poll), (started, failure, None)).await;
}

/// How long one page may take: statistics scale with their relations, other pages get `page_seconds`.
pub(crate) fn read_timeout_seconds(state: &LocationMetadataSync, page_seconds: u64) -> u64 {
    if state.kind() == WarehouseHistoryKind::Statistics {
        METADATA_POLL_SECONDS + STATISTICS_RELATION_SECONDS * state.statistics_limit as u64
    } else {
        page_seconds
    }
}

/// The page size a read asked for: statistics relations, or rows of any other table.
pub(crate) fn page_limit(state: &LocationMetadataSync) -> usize {
    if state.kind() == WarehouseHistoryKind::Statistics {
        state.statistics_limit
    } else {
        state.limit
    }
}

/// Say a stopped sync resumes, with failed reads backing off again before they stop it.
pub(crate) fn resumed_line() {
    drop(write_output(&[(
        Stream::Stderr,
        "Retrying the stopped warehouse history synchronization.\n",
    )]));
    location_warning(
        "warehouse sync retrying",
        "failed reads back off again before they stop it".to_owned(),
    );
}

/// What failed, on which table and page size, and why.
pub(crate) fn read_failure_line(state: &LocationMetadataSync, failure: &ReadFailure) -> String {
    let unit = if state.kind() == WarehouseHistoryKind::Statistics {
        "relation"
    } else {
        "row"
    };
    format!(
        "Warehouse history read failed for {} ({}-{unit} page): {}.",
        state.kind().as_str().replace('_', " "),
        page_limit(state),
        failure.reason(),
    )
}

/// Freeze `page` for delivery and name the relations it left out; a page too large to send names them once it is read again smaller.
pub(crate) fn freeze_reporting_left_out(
    state: LocationMetadataSync,
    page: WarehouseHistoryPage,
    poll: &LocationWorkPoll,
) -> Result<LocationMetadataSync, ControlError> {
    let (skipped, work): (Vec<String>, Vec<String>) =
        (page.skipped_relations.clone(), page.work_relations.clone());
    let state: LocationMetadataSync = freeze_history_page(state, page, poll)?;
    if state.pending.is_some() {
        report_skipped_relations(&state, &skipped);
        report_work_relations(&state, &work);
    }
    Ok(state)
}

/// Name the build work relations a catalog page left out, each listed beside the relation it is named after.
fn report_work_relations(state: &LocationMetadataSync, names: &[String]) {
    warn_relations(state, names, "catalog work relation left out", |listed| {
        (
            format!("{listed}: named like a build's work relation beside its model"),
            format!(
                "Warehouse catalog left out {listed}: named like SQLBuild's own work relation for \
                 a relation listed beside it. Rename it if it is a project relation.\n"
            ),
        )
    });
}

/// Name the catalog relations a page skipped as unreadable; the sync goes on and reads them again next time.
fn report_skipped_relations(state: &LocationMetadataSync, names: &[String]) {
    warn_relations(state, names, "catalog relation skipped", |listed| {
        (
            format!("{listed}: no readable columns; read again at the next sync"),
            format!(
                "Warehouse catalog skipped {listed}: no readable columns (a view whose query \
                 fails, a relation dropped while the sync read it, or no privilege on a table it \
                 reads). Its last catalog entry stays until the next sync reads it again.\n"
            ),
        )
    });
}

/// One warning and one stderr line naming `names` in the sync's namespace; nothing when empty.
fn warn_relations(
    state: &LocationMetadataSync,
    names: &[String],
    event: &str,
    texts: impl FnOnce(&str) -> (String, String),
) {
    if names.is_empty() {
        return;
    }
    let location = state.location();
    let namespace = match &location.database {
        Some(database) => format!("{database}.{}", location.schema),
        None => location.schema.clone(),
    };
    let listed: String = names
        .iter()
        .map(|name| format!("{namespace}.{name}"))
        .collect::<Vec<_>>()
        .join(", ");
    let (detail, line) = texts(&listed);
    location_warning(event, detail);
    drop(write_output(&[(Stream::Stderr, &line)]));
}

/// Log that the sync recovered, once it `completed` after a failing streak.
pub(crate) fn report_recovery(state: &mut LocationMetadataSync, completed: bool) {
    let Some(line) = completed
        .then(|| state.take_recovery_line(Utc::now()))
        .flatten()
    else {
        return;
    };
    drop(write_output(&[(Stream::Stderr, &line)]));
}

/// Report what the reader's sinks delivered once due; a reader that can't say is stopped.
pub(crate) async fn report_reader_sinks(
    mut state: LocationMetadataSync,
    (client, poll): (&LocationWorkClient, &LocationWorkPoll),
) -> Result<LocationMetadataSync, ControlError> {
    let Some(reader) = state.reader.take() else {
        return Ok(state);
    };
    let (reader, checked) = sink_check(reader).await;
    let health = match checked {
        Ok(health) => health,
        Err(error) => {
            drop(write_output(&[(
                Stream::Stderr,
                &format!(
                    "Checking event sink deliveries failed: {error}; the location restarts its reader\n"
                ),
            )]));
            stop_location_runtime(Some(reader)).await?;
            return Ok(state);
        }
    };
    state.reader = Some(reader);
    let Some(health) = health else {
        return Ok(state);
    };
    let report = LocationHealthReport {
        event_id: Uuid::now_v7(),
        session_id: poll.session_id,
        target: poll.target.clone(),
        health,
    };
    if let Err(error) = client.report_health(&report).await {
        drop(write_output(&[(
            Stream::Stderr,
            &format!("Event sink delivery report failed: {error}\n"),
        )]));
    }
    Ok(state)
}
