//! Copy the Recall of a target's finished server runs from the server into the target's own store, which alone records what has arrived.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

use chrono::{DateTime, TimeDelta, Utc};
use pyo3::Python;
use sqlbuild_core::redaction::main::redact_error_text::redact_error_text;
use sqlbuild_orchestration::platform::main::work::connect_location_work::connect_location_work;
use sqlbuild_orchestration::platform::models::{LocationHealth, LocationWorkClient};
use sqlbuild_orchestration::runs::models::{RecallDeliveryCursor, RecallDeliveryInvocation};
use sqlbuild_recall::records::main::format_timestamp::format_timestamp;
use sqlbuild_recall::records::models::{RecallRow, RowEnvelope};
use sqlbuild_recall::settings::main::resolve_recall_settings::resolve_recall_settings;
use sqlbuild_recall::settings::models::{SettingsRequest, StoreLocation, StorePurpose};
use sqlbuild_recall::store::main::delivered_invocations::delivered_invocations;
use sqlbuild_recall::store::main::ensure_sqlite_schema::ensure_sqlite_schema;
use sqlbuild_recall::store::main::insert_rows::insert_rows;
use sqlbuild_recall::store::main::open_sqlite_store::open_sqlite_store;
use sqlbuild_recall::store::models::{InsertOutcome, OpenMode, SqliteStore};
use sqlbuild_recall::store::types::RecallStore;
use uuid::Uuid;

use crate::recall::_helpers::clickhouse_store::{ClickHouseStore, ClickHouseStoreOpener};
use crate::recall::_helpers::session::notice_due;
use crate::recall::constants::{
    RECALL_DELIVERY_ERROR_CHARACTERS, RECALL_DELIVERY_INVOCATION, RECALL_DELIVERY_PASS_SECONDS,
};
use crate::recall::models::ClickHouseLocation;

/// The target's store, opened for one pass.
enum Target {
    Sqlite(SqliteStore),
    ClickHouse(ClickHouseStore),
}

/// Where the location reaches its server, and as which location.
pub struct DeliveryServer<'a> {
    pub url: &'a str,
    pub location_id: Uuid,
    pub bearer: &'a str,
}

/// One pass: list what the server holds within the store's retention, ask the store which invocations rows it has, then copy the rest, oldest run first, child rows before each invocations row. `None` when the target records no Recall. A pass stops after a time budget; the next continues.
pub fn deliver_server_recall(
    py: Python<'_>,
    (project_dir, target): (&Path, &str),
    server: &DeliveryServer<'_>,
    sqlbuild_version: &str,
) -> Option<LocationHealth> {
    let settings = match resolve_recall_settings(&SettingsRequest {
        project_dir: project_dir.to_path_buf(),
        selected_target: Some(target.to_owned()),
        purpose: StorePurpose::Record,
    }) {
        Ok(settings) if !settings.enabled => return None,
        Ok(settings) => settings,
        Err(error) => return Some(stopped((0, None, 0), &error.message)),
    };
    let since: DateTime<Utc> = Utc::now() - TimeDelta::days(i64::from(settings.retention_days));
    let started_since: String = format_timestamp(SystemTime::from(since));
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => return Some(stopped((0, None, 0), &error.to_string())),
    };
    let client: LocationWorkClient =
        match connect_location_work((server.url, server.bearer), server.location_id) {
            Ok(client) => client,
            Err(error) => return Some(stopped((0, None, 0), &error.to_string())),
        };
    let listed: Vec<RecallDeliveryInvocation> =
        match py.detach(|| runtime.block_on(client.recall_deliveries(target, since))) {
            Ok(listed) => listed,
            Err(error) => return Some(stopped((0, None, 0), &error.to_string())),
        };
    let envelope = RowEnvelope {
        invocation_id: RECALL_DELIVERY_INVOCATION.to_owned(),
        invocation_started_at: format_timestamp(SystemTime::now()),
        producer_version: sqlbuild_version.to_owned(),
    };
    let store: Target = match &settings.store {
        StoreLocation::Sqlite { path } => match open_sqlite_store(path, OpenMode::ReadWrite)
            .and_then(|store| {
                ensure_sqlite_schema(&store, &envelope, &envelope.invocation_started_at)
                    .map(|()| store)
            }) {
            Ok(store) => Target::Sqlite(store),
            Err(error) => return Some(stopped(backlog(&listed, &BTreeSet::new()), &error.message)),
        },
        StoreLocation::ClickHouse {
            config, database, ..
        } => {
            let opener = ClickHouseStoreOpener {
                location: ClickHouseLocation::new(
                    config,
                    database,
                    settings.retention_days,
                    sqlbuild_version,
                ),
                retention_notice: notice_due,
                project_dir: project_dir.to_path_buf(),
                information: Mutex::default(),
            };
            match opener.open_writer(&envelope) {
                Ok(store) => Target::ClickHouse(store),
                Err(error) => {
                    return Some(stopped(backlog(&listed, &BTreeSet::new()), &error.message));
                }
            }
        }
        StoreLocation::Unsupported {
            connection,
            adapter,
        } => {
            return Some(stopped(
                backlog(&listed, &BTreeSet::new()),
                &format!(
                    "connection `{connection}` uses adapter `{adapter}`, which cannot store Recall history"
                ),
            ));
        }
    };
    let outcome = copy_missing(
        py,
        (&runtime, &client, target),
        &store,
        (&listed, &started_since),
    );
    if let Target::ClickHouse(mut store) = store {
        store.close();
    }
    Some(outcome)
}

/// Copy what the store lacks until the budget runs out, then count what it still lacks.
fn copy_missing(
    py: Python<'_>,
    (runtime, client, target): (&tokio::runtime::Runtime, &LocationWorkClient, &str),
    store: &Target,
    (listed, started_since): (&[RecallDeliveryInvocation], &str),
) -> LocationHealth {
    let ids: Vec<String> = listed
        .iter()
        .map(|invocation| invocation.invocation_id.clone())
        .collect();
    let held = match delivered(py, store, (&ids, started_since)) {
        Ok(held) => held,
        Err(error) => return stopped(backlog(listed, &BTreeSet::new()), &error),
    };
    let deadline: Instant = Instant::now() + Duration::from_secs(RECALL_DELIVERY_PASS_SECONDS);
    let mut copied: u64 = 0;
    let mut failure: Option<String> = None;
    for invocation in listed
        .iter()
        .filter(|invocation| !held.contains(&invocation.invocation_id))
    {
        if Instant::now() >= deadline {
            break;
        }
        match copy_invocation(py, (runtime, client, target), store, invocation) {
            Ok(()) => copied += 1,
            Err(error) => {
                failure = Some(error);
                break;
            }
        }
    }
    let held = match delivered(py, store, (&ids, started_since)) {
        Ok(held) => held,
        Err(error) => return stopped(backlog(listed, &BTreeSet::new()), &error),
    };
    let (missing, oldest_missing_at, _) = backlog(listed, &held);
    match failure {
        Some(error) => stopped((missing, oldest_missing_at, copied), &error),
        None => LocationHealth::RecallDelivery {
            missing,
            oldest_missing_at,
            delivered: copied,
            error: None,
        },
    }
}

/// Every page of one invocation, each written as one batch; an invocation the server pruned meanwhile is done.
fn copy_invocation(
    py: Python<'_>,
    (runtime, client, target): (&tokio::runtime::Runtime, &LocationWorkClient, &str),
    store: &Target,
    invocation: &RecallDeliveryInvocation,
) -> Result<(), String> {
    let mut after: Option<RecallDeliveryCursor> = None;
    loop {
        let page = py
            .detach(|| {
                runtime.block_on(
                    client.recall_delivery_page(target, (&invocation.invocation_id, after)),
                )
            })
            .map_err(|error| error.to_string())?;
        let Some(page) = page else {
            return Ok(());
        };
        let envelope = RowEnvelope {
            invocation_id: invocation.invocation_id.clone(),
            invocation_started_at: invocation.invocation_started_at.clone(),
            producer_version: page.producer_version.clone(),
        };
        let rows: Vec<RecallRow> = page
            .records
            .iter()
            .map(|record| RecallRow::from_values(&envelope, record.table, &record.values))
            .collect::<Result<_, _>>()
            .map_err(|error| error.to_string())?;
        let outcome: InsertOutcome = match store {
            Target::Sqlite(store) => {
                insert_rows(store, &rows, &format_timestamp(SystemTime::now()))
            }
            Target::ClickHouse(store) => store.insert(
                &rows,
                Instant::now() + Duration::from_secs(RECALL_DELIVERY_PASS_SECONDS),
            ),
        }
        .map_err(|error| error.message)?;
        if let Some(failure) = outcome.failure {
            return Err(failure);
        }
        match page.next {
            Some(next) => after = Some(next),
            None => return Ok(()),
        }
    }
}

fn delivered(
    py: Python<'_>,
    store: &Target,
    (ids, started_since): (&[String], &str),
) -> Result<BTreeSet<String>, String> {
    match store {
        Target::Sqlite(store) => delivered_invocations(store, ids),
        Target::ClickHouse(store) => store.delivered(py, (ids, started_since)),
    }
    .map_err(|error| error.message)
}

/// How many listed invocations are not among `held`, when the oldest of their runs ended, and none copied.
fn backlog(
    listed: &[RecallDeliveryInvocation],
    held: &BTreeSet<String>,
) -> (u64, Option<DateTime<Utc>>, u64) {
    let missing: Vec<&RecallDeliveryInvocation> = listed
        .iter()
        .filter(|invocation| !held.contains(&invocation.invocation_id))
        .collect();
    (
        missing.len() as u64,
        missing
            .iter()
            .map(|invocation| invocation.run_ended_at)
            .min(),
        0,
    )
}

/// A pass that stopped early, with its error redacted and bounded.
fn stopped(
    (missing, oldest_missing_at, delivered): (u64, Option<DateTime<Utc>>, u64),
    error: &str,
) -> LocationHealth {
    LocationHealth::RecallDelivery {
        missing,
        oldest_missing_at,
        delivered,
        error: Some(
            redact_error_text(error)
                .chars()
                .take(RECALL_DELIVERY_ERROR_CHARACTERS)
                .collect(),
        ),
    }
}
