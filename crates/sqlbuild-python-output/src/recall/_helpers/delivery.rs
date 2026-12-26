//! The phases of one Recall delivery pass: reach the server, open the target's store, copy what it lacks, and report.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

use chrono::{DateTime, Utc};
use dagnet_core::redaction::main::redact_error_text::redact_error_text;
use dagnet_server::runs::models::RecallDeliveryInvocation;
use dagnet_server::runs::models::{RecallDeliveryRunCursor, RecallDeliveryRunsPage};
use pyo3::Python;
use sqlbuild_orchestration::platform::main::work::connect_location_work::connect_location_work;
use sqlbuild_orchestration::platform::models::LocationHealth;
use sqlbuild_orchestration::run_output::models::{RecallDeliveryCursor, RecallDeliveryPage};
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
use crate::recall::_helpers::stand_in::{
    Header, HeaderWatch, delivery_stand_in, settled, stand_in, watched,
};
use crate::recall::constants::{
    RECALL_DELIVERY_ERROR_CHARACTERS, RECALL_DELIVERY_INVOCATION, RECALL_DELIVERY_PASS_SECONDS,
};
use crate::recall::models::{
    ClickHouseLocation, DeliveryConnection, DeliveryServer, DeliveryStore, DeliveryTally,
};

/// The pass's own runtime and client.
pub(crate) fn connect_delivery(
    server: &DeliveryServer<'_>,
    target: &str,
) -> Result<DeliveryConnection, String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    let client = connect_location_work((server.url, server.bearer), server.location_id)
        .map_err(|error| error.to_string())?;
    Ok(DeliveryConnection {
        runtime,
        client,
        target: target.to_owned(),
    })
}

/// List the finished runs since `since` in the server's rolling windows page by page, copying what the store lacks of each page before fetching the next and counting what it still lacks; the store opens at the first page that lists anything, and closes when the pass ends. The first step that fails ends the pass with its error.
pub(crate) fn deliver_listed(
    py: Python<'_>,
    connection: &DeliveryConnection,
    target_store: (&Path, &RecallSettings, &str),
    since: DateTime<Utc>,
) -> (DeliveryTally, Option<String>) {
    let deadline: Instant = Instant::now() + Duration::from_secs(RECALL_DELIVERY_PASS_SECONDS);
    let mut tally: DeliveryTally = DeliveryTally::default();
    let mut store: Option<DeliveryStore> = None;
    let mut after: Option<RecallDeliveryRunCursor> = None;
    let error: Option<String> = loop {
        let page: RecallDeliveryRunsPage = match py.detach(|| {
            connection
                .runtime
                .block_on(
                    connection
                        .client
                        .recall_delivery_runs(&connection.target, since, after),
                )
        }) {
            Ok(page) => page,
            Err(error) => break Some(error.to_string()),
        };
        tally.run_log_days = page.run_log_days;
        tally.since = Some(since);
        let listed: Vec<RecallDeliveryInvocation> = page
            .invocations
            .into_iter()
            .filter(|invocation| started_since(invocation, since))
            .collect();
        if !listed.is_empty() {
            let opened = match store
                .take()
                .map_or_else(|| open_delivery_store(target_store), Ok)
            {
                Ok(opened) => opened,
                Err(error) => {
                    tally = count_backlog(tally, (&listed, &BTreeSet::new()));
                    break Some(error);
                }
            };
            let failure: Option<String>;
            (tally, failure) =
                copy_missing(py, (connection, &opened), (&listed, since, deadline), tally);
            store = Some(opened);
            if let Some(error) = failure {
                break Some(error);
            }
        }
        match page.next {
            Some(next) => after = Some(next),
            None => break None,
        }
    };
    if let Some(store) = store {
        close_delivery_store(store);
    }
    (tally, error)
}

/// Whether the invocation started inside the store's retention, which is what a ClickHouse store keeps and what is asked of it; a start that does not parse counts as inside.
fn started_since(invocation: &RecallDeliveryInvocation, since: DateTime<Utc>) -> bool {
    invocation_start(invocation).is_none_or(|started| started >= since)
}

/// When the invocation started, when its start parses.
fn invocation_start(invocation: &RecallDeliveryInvocation) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(&invocation.invocation_started_at)
        .map_or(None, |started| Some(started.with_timezone(&Utc)))
}

/// The target's store, ready to write.
fn open_delivery_store(
    (project_dir, settings, sqlbuild_version): (&Path, &RecallSettings, &str),
) -> Result<DeliveryStore, String> {
    let envelope = RowEnvelope {
        invocation_id: RECALL_DELIVERY_INVOCATION.to_owned(),
        invocation_started_at: format_timestamp(SystemTime::now()),
        producer_version: sqlbuild_version.to_owned(),
    };
    match &settings.store {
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
    }
}

/// A ClickHouse store's sessions close at the end of the pass; a SQLite store closes when dropped.
fn close_delivery_store(store: DeliveryStore) {
    if let DeliveryStore::ClickHouse(mut store) = store {
        store.close();
    }
}

/// `tally` with one page added: copy what the store lacks of it until the pass's deadline, then count what it still lacks, with the copy's failure. The store is asked only about invocations that started no earlier than the page's earliest start. A store that cannot be read counts the whole page as missing.
fn copy_missing(
    py: Python<'_>,
    (connection, store): (&DeliveryConnection, &DeliveryStore),
    (listed, since, deadline): (&[RecallDeliveryInvocation], DateTime<Utc>, Instant),
    tally: DeliveryTally,
) -> (DeliveryTally, Option<String>) {
    let ids: Vec<String> = listed
        .iter()
        .map(|invocation| invocation.invocation_id.clone())
        .collect();
    let earliest: DateTime<Utc> = listed
        .iter()
        .map(invocation_start)
        .collect::<Option<Vec<DateTime<Utc>>>>()
        .and_then(|starts| starts.into_iter().min())
        .unwrap_or(since);
    let started_since: String = format_timestamp(SystemTime::from(earliest));
    let copied = delivered(py, store, (&ids, &started_since))
        .map(|held| copy_unheld(py, (connection, store), (listed, &held), deadline));
    let held = delivered(py, store, (&ids, &started_since));
    match (copied, held) {
        (Ok(((copied, incomplete), failure)), Ok(held)) => (
            count_backlog(
                DeliveryTally {
                    delivered: tally.delivered + copied,
                    incomplete: tally.incomplete + incomplete,
                    ..tally
                },
                (listed, &held),
            ),
            failure,
        ),
        (Err(error), _) | (_, Err(error)) => (
            count_backlog(tally, (listed, &BTreeSet::new())),
            Some(error),
        ),
    }
}

/// Copy each listed invocation not among `held`, oldest run first, until the deadline passes or one fails; how many it copied, how many of those with a header written for them, and the failure. One still waiting for its header is not counted.
fn copy_unheld(
    py: Python<'_>,
    (connection, store): (&DeliveryConnection, &DeliveryStore),
    (listed, held): (&[RecallDeliveryInvocation], &BTreeSet<String>),
    deadline: Instant,
) -> ((u64, u64), Option<String>) {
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

/// Every page of one invocation, each written as one batch, then, once its header is settled, the header if its worker never recorded one and its delivery rows, stand-ins for any its worker never wrote: whether it ended with its own header, or `None` while it waits. The delivery rows come last, since with the header the invocation-stream one marks the invocation delivered. An invocation the server pruned meanwhile is done.
fn copy_invocation(
    py: Python<'_>,
    connection: &DeliveryConnection,
    store: &DeliveryStore,
    invocation: &RecallDeliveryInvocation,
) -> Result<Option<bool>, String> {
    let mut after: Option<RecallDeliveryCursor> = None;
    let mut watch: HeaderWatch = HeaderWatch::default();
    let mut delivery: Vec<RecallRow> = Vec::new();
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
        delivery.extend(insert_page(store, page_rows(invocation, &page)?)?);
        watch = watched(watch, &page.records);
        let Some(next) = page.next else {
            let now: DateTime<Utc> = Utc::now();
            let header: Header = stand_in(&watch, (invocation, &page.producer_version), now);
            let stand_ins: Option<Vec<RecallRow>> = delivery_stand_in(
                &watch,
                (invocation, &page.producer_version),
                &format_timestamp(SystemTime::from(now)),
            );
            return match (header, stand_ins) {
                (Header::Waiting, _) => Ok(None),
                (Header::Own, Some(_)) if !settled(&watch, invocation, now) => Ok(None),
                (Header::Own, stand_ins) => {
                    insert_batch(store, &stand_ins.unwrap_or(delivery)).map(|()| Some(true))
                }
                (Header::StandIn(header), stand_ins) => {
                    insert_batch(store, &[header])?;
                    insert_batch(store, &stand_ins.unwrap_or(delivery)).map(|()| Some(false))
                }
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

/// A page's other rows, then its invocations row once they are all in; its delivery rows are returned unwritten, for the copy to write once the invocation's header is settled, since a store that holds the header and the invocation-stream delivery row has the whole invocation.
fn insert_page(store: &DeliveryStore, rows: Vec<RecallRow>) -> Result<Vec<RecallRow>, String> {
    let (delivery, rows): (Vec<RecallRow>, Vec<RecallRow>) = rows
        .into_iter()
        .partition(|row| row.table == Table::Delivery);
    let (invocations, others): (Vec<RecallRow>, Vec<RecallRow>) = rows
        .into_iter()
        .partition(|row| row.table == Table::Invocations);
    insert_batch(store, &others)?;
    insert_batch(store, &invocations)?;
    Ok(delivery)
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

/// The listed invocations the store holds whole: their header and a delivery row.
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

/// `tally` with the listed invocations not among `held` added to the pass's backlog, keeping the earliest end of their runs.
fn count_backlog(
    tally: DeliveryTally,
    (listed, held): (&[RecallDeliveryInvocation], &BTreeSet<String>),
) -> DeliveryTally {
    listed
        .iter()
        .filter(|invocation| !held.contains(&invocation.invocation_id))
        .fold(tally, |tally, invocation| DeliveryTally {
            missing: tally.missing + 1,
            oldest_missing_at: Some(
                tally
                    .oldest_missing_at
                    .map_or(invocation.run_ended_at, |oldest| {
                        oldest.min(invocation.run_ended_at)
                    }),
            ),
            ..tally
        })
}

/// The pass's report from what it counted, with its error, if any, redacted and bounded.
pub(crate) fn delivery_report(tally: DeliveryTally, error: Option<&str>) -> LocationHealth {
    LocationHealth::RecallDelivery {
        missing: tally.missing,
        run_log_days: tally.run_log_days,
        since: tally.since,
        oldest_missing_at: tally.oldest_missing_at,
        delivered: tally.delivered,
        incomplete: tally.incomplete,
        error: error.map(|error| {
            redact_error_text(error)
                .chars()
                .take(RECALL_DELIVERY_ERROR_CHARACTERS)
                .collect()
        }),
    }
}
