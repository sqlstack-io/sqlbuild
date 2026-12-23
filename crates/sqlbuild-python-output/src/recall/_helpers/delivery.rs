//! The phases of one Recall delivery pass: reach the server, open the target's store, copy what it lacks, and report.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

use chrono::{DateTime, Utc};
use dagnet_core::redaction::main::redact_error_text::redact_error_text;
use pyo3::Python;
use sqlbuild_orchestration::platform::main::work::connect_location_work::connect_location_work;
use sqlbuild_orchestration::platform::models::LocationHealth;
use sqlbuild_orchestration::run_output::models::{RecallDeliveryCursor, RecallDeliveryPage};
use sqlbuild_orchestration::run_core::runs::models::RecallDeliveryInvocation;
use sqlbuild_recall::records::main::format_timestamp::format_timestamp;
use sqlbuild_recall::records::models::{RecallRow, RowEnvelope};
use sqlbuild_recall::schema::models::Table;
use sqlbuild_recall::settings::models::{RecallSettings, StoreLocation};
use sqlbuild_recall::store::main::ensure_sqlite_schema::ensure_sqlite_schema;
use sqlbuild_recall::store::main::insert_rows::insert_rows;
use sqlbuild_recall::store::main::open_sqlite_store::open_sqlite_store;
use sqlbuild_recall::store::models::{InsertOutcome, OpenMode};
use sqlbuild_recall::store::types::RecallStore;
use sqlbuild_recall::writer::main::delivered_invocations::delivered_invocations;

use crate::recall::_helpers::clickhouse_store::ClickHouseStoreOpener;
use crate::recall::_helpers::session::notice_due;
use crate::recall::_helpers::stand_in::{Header, HeaderWatch, stand_in, watched};
use crate::recall::constants::{
    RECALL_DELIVERY_ERROR_CHARACTERS, RECALL_DELIVERY_INVOCATION, RECALL_DELIVERY_PASS_SECONDS,
};
use crate::recall::models::{
    ClickHouseLocation, DeliveryConnection, DeliveryServer, DeliveryStore,
};

/// The pass's own runtime and client, and the finished runs' worker invocations the server lists since `since`.
pub(crate) fn connect_delivery(
    py: Python<'_>,
    server: &DeliveryServer<'_>,
    target: &str,
    since: DateTime<Utc>,
) -> Result<(DeliveryConnection, Vec<RecallDeliveryInvocation>), Box<LocationHealth>> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| Box::new(stopped((0, None), (0, 0), &error.to_string())))?;
    let client = connect_location_work((server.url, server.bearer), server.location_id)
        .map_err(|error| Box::new(stopped((0, None), (0, 0), &error.to_string())))?;
    let listed: Vec<RecallDeliveryInvocation> = py
        .detach(|| runtime.block_on(client.recall_deliveries(target, since)))
        .map_err(|error| Box::new(stopped((0, None), (0, 0), &error.to_string())))?
        .into_iter()
        .filter(|invocation| started_since(invocation, since))
        .collect();
    Ok((
        DeliveryConnection {
            runtime,
            client,
            target: target.to_owned(),
        },
        listed,
    ))
}

/// Whether the invocation started inside the store's retention, which is what a ClickHouse store keeps and what is asked of it; a start that does not parse counts as inside.
fn started_since(invocation: &RecallDeliveryInvocation, since: DateTime<Utc>) -> bool {
    DateTime::parse_from_rfc3339(&invocation.invocation_started_at)
        .map_or(true, |started| started >= since)
}

/// The target's store, ready to write; a store that cannot open reports everything listed as missing.
pub(crate) fn open_delivery_store(
    project_dir: &Path,
    settings: &RecallSettings,
    listed: &[RecallDeliveryInvocation],
    sqlbuild_version: &str,
) -> Result<DeliveryStore, Box<LocationHealth>> {
    let envelope = RowEnvelope {
        invocation_id: RECALL_DELIVERY_INVOCATION.to_owned(),
        invocation_started_at: format_timestamp(SystemTime::now()),
        producer_version: sqlbuild_version.to_owned(),
    };
    let opened: Result<DeliveryStore, String> = match &settings.store {
        StoreLocation::Sqlite { path } => open_sqlite_store(path, OpenMode::ReadWrite)
            .and_then(|store| {
                ensure_sqlite_schema(&store, &envelope, &envelope.invocation_started_at)
                    .map(|()| DeliveryStore::Sqlite(store))
            })
            .map_err(|error| error.message),
        StoreLocation::ClickHouse {
            config, database, ..
        } => ClickHouseStoreOpener {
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
        .open_writer(&envelope)
        .map(DeliveryStore::ClickHouse)
        .map_err(|error| error.message),
        StoreLocation::Unsupported {
            connection,
            adapter,
        } => Err(format!(
            "connection `{connection}` uses adapter `{adapter}`, which cannot store Recall history"
        )),
    };
    opened.map_err(|error| Box::new(stopped(backlog(listed, &BTreeSet::new()), (0, 0), &error)))
}

/// A ClickHouse store's sessions close at the end of the pass; a SQLite store closes when dropped.
pub(crate) fn close_delivery_store(store: DeliveryStore) {
    if let DeliveryStore::ClickHouse(mut store) = store {
        store.close();
    }
}

/// Copy what the store lacks until the budget runs out, then count what it still lacks.
pub(crate) fn copy_missing(
    py: Python<'_>,
    connection: &DeliveryConnection,
    store: &DeliveryStore,
    (listed, started_since): (&[RecallDeliveryInvocation], &str),
) -> LocationHealth {
    let ids: Vec<String> = listed
        .iter()
        .map(|invocation| invocation.invocation_id.clone())
        .collect();
    let copied = delivered(py, store, (&ids, started_since))
        .map(|held| copy_unheld(py, connection, store, (listed, &held)));
    let held = delivered(py, store, (&ids, started_since));
    match (copied, held) {
        (Ok(((copied, incomplete), None)), Ok(held)) => {
            let (missing, oldest_missing_at) = backlog(listed, &held);
            LocationHealth::RecallDelivery {
                missing,
                oldest_missing_at,
                delivered: copied,
                incomplete,
                error: None,
            }
        }
        (Ok(((copied, incomplete), Some(error))), Ok(held)) => {
            stopped(backlog(listed, &held), (copied, incomplete), &error)
        }
        (Err(error), _) | (_, Err(error)) => {
            stopped(backlog(listed, &BTreeSet::new()), (0, 0), &error)
        }
    }
}

/// Copy each listed invocation not among `held`, oldest run first, until the budget runs out or one fails; how many it copied, how many of those with a header written for them, and the failure. One still waiting for its header is not counted.
fn copy_unheld(
    py: Python<'_>,
    connection: &DeliveryConnection,
    store: &DeliveryStore,
    (listed, held): (&[RecallDeliveryInvocation], &BTreeSet<String>),
) -> ((u64, u64), Option<String>) {
    let deadline: Instant = Instant::now() + Duration::from_secs(RECALL_DELIVERY_PASS_SECONDS);
    let (mut copied, mut incomplete): (u64, u64) = (0, 0);
    for invocation in listed {
        if held.contains(&invocation.invocation_id) {
            continue;
        }
        if Instant::now() >= deadline {
            break;
        }
        match copy_invocation(py, connection, store, invocation) {
            Ok(Some(own)) => {
                copied += 1;
                incomplete += u64::from(!own);
            }
            Ok(None) => {}
            Err(error) => return ((copied, incomplete), Some(error)),
        }
    }
    ((copied, incomplete), None)
}

/// Every page of one invocation, each written as one batch, then a header for one that recorded none once no more of its rows can come: whether it ended with its own header, or `None` while it waits for one. An invocation the server pruned meanwhile is done.
fn copy_invocation(
    py: Python<'_>,
    connection: &DeliveryConnection,
    store: &DeliveryStore,
    invocation: &RecallDeliveryInvocation,
) -> Result<Option<bool>, String> {
    let mut after: Option<RecallDeliveryCursor> = None;
    let mut watch: HeaderWatch = HeaderWatch::default();
    loop {
        let page: Option<RecallDeliveryPage> = py
            .detach(|| {
                connection.runtime.block_on(
                    connection.client.recall_delivery_page(
                        &connection.target,
                        (&invocation.invocation_id, after),
                    ),
                )
            })
            .map_err(|error| error.to_string())?;
        let Some(page) = page else {
            return Ok(Some(true));
        };
        insert_page(store, page_rows(invocation, &page)?)?;
        watch = watched(watch, &page.records);
        let Some(next) = page.next else {
            return match stand_in(&watch, (invocation, &page.producer_version), Utc::now()) {
                Header::Own => Ok(Some(true)),
                Header::StandIn(header) => insert_batch(store, &[header]).map(|()| Some(false)),
                Header::Waiting => Ok(None),
            };
        };
        after = Some(next);
    }
}

/// A page's records as rows of the invocation, in the producer version that wrote them.
fn page_rows(
    invocation: &RecallDeliveryInvocation,
    page: &RecallDeliveryPage,
) -> Result<Vec<RecallRow>, String> {
    let envelope = RowEnvelope {
        invocation_id: invocation.invocation_id.clone(),
        invocation_started_at: invocation.invocation_started_at.clone(),
        producer_version: page.producer_version.clone(),
    };
    page.records
        .iter()
        .map(|record| RecallRow::from_values(&envelope, record.table, &record.values))
        .collect::<Result<_, _>>()
        .map_err(|error| error.to_string())
}

/// A page's other rows, then its invocations row once they are all in: a store that holds the invocations row has the whole invocation, even where tables are written apart.
fn insert_page(store: &DeliveryStore, rows: Vec<RecallRow>) -> Result<(), String> {
    let (invocations, others): (Vec<RecallRow>, Vec<RecallRow>) = rows
        .into_iter()
        .partition(|row| row.table == Table::Invocations);
    insert_batch(store, &others)?;
    insert_batch(store, &invocations)
}

/// One batch into the store; a batch the store refuses is the failure.
fn insert_batch(store: &DeliveryStore, rows: &[RecallRow]) -> Result<(), String> {
    if rows.is_empty() {
        return Ok(());
    }
    let outcome: InsertOutcome = match store {
        DeliveryStore::Sqlite(store) => {
            insert_rows(store, rows, &format_timestamp(SystemTime::now()))
        }
        DeliveryStore::ClickHouse(store) => store.insert(
            rows,
            Instant::now() + Duration::from_secs(RECALL_DELIVERY_PASS_SECONDS),
        ),
    }
    .map_err(|error| error.message)?;
    outcome.failure.map_or(Ok(()), Err)
}

/// The listed invocations whose invocations row the store has.
fn delivered(
    py: Python<'_>,
    store: &DeliveryStore,
    (ids, started_since): (&[String], &str),
) -> Result<BTreeSet<String>, String> {
    match store {
        DeliveryStore::Sqlite(store) => delivered_invocations(store, ids),
        DeliveryStore::ClickHouse(store) => store.delivered(py, (ids, started_since)),
    }
    .map_err(|error| error.message)
}

/// How many listed invocations are not among `held`, and when the oldest of their runs ended.
fn backlog(
    listed: &[RecallDeliveryInvocation],
    held: &BTreeSet<String>,
) -> (u64, Option<DateTime<Utc>>) {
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
    )
}

/// A pass that stopped early with its backlog and what it copied, its error redacted and bounded.
pub(crate) fn stopped(
    (missing, oldest_missing_at): (u64, Option<DateTime<Utc>>),
    (delivered, incomplete): (u64, u64),
    error: &str,
) -> LocationHealth {
    LocationHealth::RecallDelivery {
        missing,
        oldest_missing_at,
        delivered,
        incomplete,
        error: Some(
            redact_error_text(error)
                .chars()
                .take(RECALL_DELIVERY_ERROR_CHARACTERS)
                .collect(),
        ),
    }
}
