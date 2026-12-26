//! The server and the target's store as the host of a Recall delivery pass, which DagNet runs: the listing comes from the server, and the store alone records what has arrived.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

use chrono::{DateTime, Utc};
use dagnet_server::recall_delivery::constants::RECALL_DELIVERY_PASS_SECONDS;
use dagnet_server::recall_delivery::types::RecallDeliveryHost;
use dagnet_server::runs::models::RecallDeliveryInvocation;
use dagnet_server::runs::models::{RecallDeliveryRunCursor, RecallDeliveryRunsPage};
use pyo3::Python;
use sqlbuild_orchestration::platform::main::work::connect_location_work::connect_location_work;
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
use crate::recall::constants::RECALL_DELIVERY_INVOCATION;
use crate::recall::models::{
    ClickHouseLocation, DeliveryConnection, DeliveryHost, DeliveryServer, DeliveryStore,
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

impl RecallDeliveryHost for DeliveryHost<'_, '_> {
    type Sink = DeliveryStore;

    fn list(
        &self,
        since: DateTime<Utc>,
        after: Option<RecallDeliveryRunCursor>,
    ) -> Result<RecallDeliveryRunsPage, String> {
        let (connection, _) = self.ready.as_ref().map_err(Clone::clone)?;
        self.py
            .detach(|| {
                connection
                    .runtime
                    .block_on(connection.client.recall_delivery_runs(
                        &connection.target,
                        since,
                        after,
                    ))
            })
            .map_err(|error| error.to_string())
    }

    fn open_sink(&self) -> Result<DeliveryStore, String> {
        let (_, settings) = self.ready.as_ref().map_err(Clone::clone)?;
        open_delivery_store((self.project_dir, settings, self.sqlbuild_version))
    }

    fn delivered(
        &self,
        sink: &DeliveryStore,
        (ids, started_since): (&[String], DateTime<Utc>),
    ) -> Result<BTreeSet<String>, String> {
        let started_since: String = format_timestamp(SystemTime::from(started_since));
        match sink {
            DeliveryStore::Sqlite(store) => delivered_invocations(store, ids),
            DeliveryStore::ClickHouse(store) => store.delivered(self.py, (ids, &started_since)),
        }
        .map_err(|error| error.message)
    }

    fn copy_invocation(
        &self,
        sink: &DeliveryStore,
        invocation: &RecallDeliveryInvocation,
    ) -> Result<Option<bool>, String> {
        let (connection, _) = self.ready.as_ref().map_err(Clone::clone)?;
        copy_invocation(self.py, connection, sink, invocation)
    }

    /// A ClickHouse store's sessions close at the end of the pass; a SQLite store closes when dropped.
    fn close_sink(&self, sink: DeliveryStore) {
        if let DeliveryStore::ClickHouse(mut store) = sink {
            store.close();
        }
    }
}
