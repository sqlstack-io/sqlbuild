//! Store the requests the server recorded in its control database's Recall tables, a batch per transaction, and count and log those it drops.

use std::sync::atomic::Ordering;

use chrono::SecondsFormat;
use sqlbuild_recall::records::models::{RowEnvelope, ServerRequestFacts};
use tokio::sync::{mpsc, watch};
use uuid::Uuid;

use crate::health::_helpers::dropped_requests::log_dropped_requests;
use crate::health::constants::{SERVER_REQUEST_BATCH, SERVER_REQUEST_QUEUE, SERVER_STOPPED_REASON};
use crate::releases::main::release_version::release_version;
use crate::store_recall::main::append_recall::append_recall;
use dagnet_server::health::models::ServerHealth;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::main::write::write;
use dagnet_store::store::models::{ControlStore, Parameter};

/// The queue timed requests are recorded through, the writer that drains it, and the switch that stops it: until every sender is gone, or until the switch is set, it stores each batch under this server's `server/<id>` invocation, naming each read snapshot's target. A batch the store refuses is dropped, and once stopped, the batch it was storing and every request still queued are dropped too; drops, those the full queue refused included, are logged once per batch with the reason.
pub(crate) fn record_server_requests(
    store: ControlStore,
    health: ServerHealth,
) -> (
    mpsc::Sender<ServerRequestFacts>,
    (
        impl Future<Output = ()> + Send + 'static,
        watch::Sender<bool>,
    ),
) {
    let (queue, recorded) = mpsc::channel(SERVER_REQUEST_QUEUE);
    let (stop, stopping) = watch::channel(false);
    (
        queue,
        (
            write_server_requests(store, health, recorded, stopping),
            stop,
        ),
    )
}

async fn write_server_requests(
    store: ControlStore,
    health: ServerHealth,
    mut recorded: mpsc::Receiver<ServerRequestFacts>,
    mut stopping: watch::Receiver<bool>,
) {
    let envelope = RowEnvelope {
        invocation_id: format!("server/{}", health.server_id()),
        invocation_started_at: health
            .started_at
            .to_rfc3339_opts(SecondsFormat::Micros, true),
        producer_version: release_version().unwrap_or("unknown").into(),
    };
    let mut logged: u64 = 0;
    let mut batch: Vec<ServerRequestFacts> = Vec::with_capacity(SERVER_REQUEST_BATCH);
    let mut stopped = false;
    while !stopped {
        let received = tokio::select! {
            received = recorded.recv_many(&mut batch, SERVER_REQUEST_BATCH) => received,
            Ok(_) = stopping.wait_for(|stop| *stop) => 0,
        };
        if received == 0 {
            stopped = *stopping.borrow();
            break;
        }
        let requests = std::mem::take(&mut batch);
        let count = requests.len() as u64;
        let refused = tokio::select! {
            stored = store_requests(&store, &envelope, requests) => stored
                .err()
                .map(|error| format!("the control database refused them: {error}")),
            Ok(_) = stopping.wait_for(|stop| *stop) => {
                stopped = true;
                Some(SERVER_STOPPED_REASON.to_owned())
            }
        };
        if refused.is_some() {
            health.dropped_requests.fetch_add(count, Ordering::Relaxed);
        }
        let reason = refused.unwrap_or_else(|| "the queue was full".to_owned());
        logged = log_dropped_requests(&health, logged, &reason);
    }
    if stopped {
        recorded.close();
        health
            .dropped_requests
            .fetch_add(recorded.len() as u64, Ordering::Relaxed);
    }
    let reason = if stopped {
        SERVER_STOPPED_REASON
    } else {
        "the queue was full"
    };
    log_dropped_requests(&health, logged, reason);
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
