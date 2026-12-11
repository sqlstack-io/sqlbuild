//! Store the requests the server recorded in its control database's Recall tables, a batch per transaction, and count and log those it drops.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use chrono::SecondsFormat;
use sqlbuild_recall::records::models::{RowEnvelope, ServerRequestFacts};
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::health::constants::{SERVER_REQUEST_BATCH, SERVER_REQUEST_QUEUE};
use crate::health::main::_log_dropped_requests::log_dropped_requests;
use crate::health::models::{RecordedRequests, ServerHealth};
use crate::releases::main::release_version::release_version;
use crate::store::errors::ControlError;
use crate::store::main::append_recall::append_recall;
use crate::store::main::query::query;
use crate::store::main::write::write;
use crate::store::models::{ControlStore, Parameter};

/// The queue timed requests are recorded through, and the writer that drains it: until every sender is gone, it stores each batch under this server's `server/<id>` invocation, naming each read snapshot's target. A batch the store refuses is dropped; drops, those the full queue refused included, are logged once per batch with the reason, and the requests still queued when the writer stops are counted and logged as dropped.
pub(crate) fn record_server_requests(
    store: ControlStore,
    health: ServerHealth,
) -> (
    mpsc::Sender<ServerRequestFacts>,
    impl Future<Output = ()> + Send + 'static,
) {
    let (queue, recorded) = mpsc::channel(SERVER_REQUEST_QUEUE);
    let recorded = RecordedRequests {
        queue: recorded,
        dropped: Arc::clone(&health.dropped_requests),
    };
    (queue, write_server_requests(store, health, recorded))
}

async fn write_server_requests(
    store: ControlStore,
    health: ServerHealth,
    mut recorded: RecordedRequests,
) {
    let envelope = RowEnvelope {
        invocation_id: format!("server/{}", health.server_id),
        invocation_started_at: health
            .started_at
            .to_rfc3339_opts(SecondsFormat::Micros, true),
        producer_version: release_version().unwrap_or("unknown").into(),
    };
    let mut logged: u64 = 0;
    let mut batch: Vec<ServerRequestFacts> = Vec::with_capacity(SERVER_REQUEST_BATCH);
    while recorded
        .queue
        .recv_many(&mut batch, SERVER_REQUEST_BATCH)
        .await
        > 0
    {
        let requests = std::mem::take(&mut batch);
        let count = requests.len() as u64;
        let reason = match store_requests(&store, &envelope, requests).await {
            Ok(()) => "the queue was full".to_owned(),
            Err(error) => {
                health.dropped_requests.fetch_add(count, Ordering::Relaxed);
                format!("the control database refused them: {error}")
            }
        };
        let dropped = health.dropped_requests.load(Ordering::Relaxed);
        if dropped > logged {
            log_dropped_requests(dropped - logged, dropped, &reason);
            logged = dropped;
        }
    }
}

async fn store_requests(
    store: &ControlStore,
    envelope: &RowEnvelope,
    requests: Vec<ServerRequestFacts>,
) -> Result<(), ControlError> {
    write(store, |transaction| async move {
        let mut transaction = transaction;
        for mut request in requests {
            let snapshot = request.snapshot_id.as_deref().map(Uuid::parse_str);
            if let Some(snapshot_id) = snapshot
                .transpose()
                .map_err(|error| ControlError::Invalid(format!("snapshot ID: {error}")))?
            {
                let rows;
                (transaction, rows) = query(
                    transaction,
                    "SELECT target FROM sqb_snapshots WHERE snapshot_id=$1",
                    vec![Parameter::Id(snapshot_id)],
                )
                .await?;
                request.target = rows
                    .first()
                    .and_then(|row| row["target"].as_str())
                    .map(str::to_owned);
            }
            (transaction, _) = append_recall(transaction, &request.row(envelope)).await?;
        }
        Ok((transaction, ()))
    })
    .await
}
