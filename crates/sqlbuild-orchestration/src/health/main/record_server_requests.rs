//! Store the requests the server recorded in its control database's Recall tables, a batch per transaction, and count and log those it drops.

use std::sync::atomic::Ordering;

use chrono::SecondsFormat;
use sqlbuild_recall::records::main::server_request_row::server_request_row;
use sqlbuild_recall::records::models::{RowEnvelope, ServerRequestFacts};
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::health::constants::SERVER_REQUEST_BATCH;
use crate::health::models::ServerHealth;
use crate::releases::main::release_version::release_version;
use crate::store::errors::ControlError;
use crate::store::main::append_recall::append_recall;
use crate::store::main::query::query;
use crate::store::main::write::write;
use crate::store::models::{ControlStore, Parameter};

/// Until every sender is gone, store each batch of `recorded` under this server's `server/<id>` invocation, naming each decoded snapshot's target. A batch the store refuses is dropped; drops, those the full queue refused included, are logged once per batch with the reason.
pub(crate) async fn record_server_requests(
    store: ControlStore,
    health: ServerHealth,
    mut recorded: mpsc::Receiver<ServerRequestFacts>,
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
    while recorded.recv_many(&mut batch, SERVER_REQUEST_BATCH).await > 0 {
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
            eprintln!(
                "server_requests_dropped records={} total={dropped} reason={reason:?}",
                dropped - logged
            );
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
            if let Some(snapshot_id) = request
                .snapshot_id
                .as_deref()
                .and_then(|id| Uuid::parse_str(id).ok())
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
            (transaction, _) =
                append_recall(transaction, &server_request_row(envelope, &request)).await?;
        }
        Ok((transaction, ()))
    })
    .await
}
