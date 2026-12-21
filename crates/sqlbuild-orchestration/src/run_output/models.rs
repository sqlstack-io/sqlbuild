//! Worker output batches, the store that keeps them, and the index, pages and searches people read.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::run_output::types::NodeLogReport;
use crate::runs::models::RunChange;
use dagnet_server::run_output::models::{OutputBatch, OutputSegment, OutputStream};

/// `server.toml`'s `[output]`: the store's URL and the most text kept per run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OutputSettings {
    /// `file:///path` or `s3://bucket/prefix`; `None` keeps output in `output` beside a SQLite control store.
    pub store: Option<String>,
    pub max_bytes_per_run: Option<u64>,
}

/// A worker's run output on its way to the server: lines assembled per node and stream, sent in batches by one thread.
#[derive(Debug)]
pub struct RunOutputUploader {
    pub(crate) shared: Arc<UploadShared>,
    pub(crate) sender: std::sync::Mutex<Option<std::thread::JoinHandle<()>>>,
}

#[derive(Debug, Default)]
pub(crate) struct UploadShared {
    pub(crate) state: std::sync::Mutex<UploadState>,
    pub(crate) wake: std::sync::Condvar,
    /// How long the sender retries while the server is unreachable, and a printing thread waits for it.
    pub(crate) grace: std::time::Duration,
    /// Set once the worker has given up on its server; the sender stops retrying then.
    pub(crate) lost: Arc<std::sync::atomic::AtomicBool>,
}

/// What the capture has handed over and the sender has still to send.
#[derive(Debug, Default)]
pub(crate) struct UploadState {
    /// The bytes after each node and stream's last newline, keyed by node key, empty outside any node.
    pub(crate) partial: std::collections::BTreeMap<(String, OutputStream), Vec<u8>>,
    pub(crate) segments: Vec<OutputSegment>,
    pub(crate) batch_bytes: usize,
    pub(crate) batch_started: Option<std::time::Instant>,
    pub(crate) queued: std::collections::VecDeque<OutputBatch>,
    pub(crate) next_batch: u64,
    /// Bytes dropped since the last segment, reported on the next one.
    pub(crate) unreported_drops: u64,
    pub(crate) closing: Option<std::time::Instant>,
    pub(crate) summary: UploadSummary,
}

/// How a worker's run output went: batches stored, bytes it could not send, and why sending stopped.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UploadSummary {
    pub stored_batches: u64,
    pub dropped_bytes: u64,
    pub failure: Option<String>,
}

/// A worker's `ctx.log` lines, sent by a background thread about every second so a node never waits on the server.
#[derive(Debug)]
pub struct NodeLogSender {
    pub(crate) shared: Arc<NodeLogShared>,
    pub(crate) thread: std::sync::Mutex<Option<std::thread::JoinHandle<()>>>,
}

/// What the sender and its thread share: the waiting lines, the thread's wake-up, and how lines are reported.
#[derive(Debug)]
pub(crate) struct NodeLogShared {
    pub(crate) state: std::sync::Mutex<NodeLogState>,
    pub(crate) wake: std::sync::Condvar,
    pub(crate) report: Box<dyn NodeLogReport>,
}

/// The lines waiting to be sent, and what each node has logged and had acknowledged.
#[derive(Debug, Default)]
pub(crate) struct NodeLogState {
    /// Each waiting line as its node key, event key and change, in the order they were logged.
    pub(crate) queue: std::collections::VecDeque<(String, String, RunChange)>,
    /// When the oldest waiting line was logged.
    pub(crate) oldest: Option<std::time::Instant>,
    /// How many lines each node has logged, kept or not.
    pub(crate) logged: std::collections::BTreeMap<String, usize>,
    /// The event keys the server acknowledged.
    pub(crate) sent: std::collections::BTreeSet<String>,
    /// The nodes whose lines the thread is sending now.
    pub(crate) sending: std::collections::BTreeSet<String>,
    /// How many finishing nodes are waiting for their lines to go.
    pub(crate) flushing: usize,
    pub(crate) closing: bool,
}

/// One invocation's records; the server owns its claim namespace, start time and version.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RecallBatch {
    pub invocation_id: String,
    pub records: Vec<RecallRecord>,
}

#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RecallRecord {
    pub table: sqlbuild_recall::schema::models::Table,
    pub values: BTreeMap<String, sqlbuild_recall::records::models::RecallValue>,
}

/// A finished run's worker invocation the server still holds, for its location to copy into the target's own Recall store.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RecallDeliveryInvocation {
    pub invocation_id: String,
    /// RFC 3339, as the invocation's rows carry it.
    pub invocation_started_at: String,
    pub run_id: uuid::Uuid,
    pub run_ended_at: chrono::DateTime<chrono::Utc>,
}

/// Where the next page of an invocation's rows starts: a Recall table and how many of its rows came before.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RecallDeliveryCursor {
    pub table: sqlbuild_recall::schema::models::Table,
    pub offset: u64,
}

/// One page of an invocation's rows, child tables first and its invocations row last.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RecallDeliveryPage {
    pub producer_version: String,
    pub records: Vec<RecallRecord>,
    /// Absent once the page holds the invocation's last row.
    pub next: Option<RecallDeliveryCursor>,
}

/// Differing retries retain conflict evidence while preserving the first output bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct OutputPublication {
    pub inserted: u32,
    pub duplicates: u32,
    pub conflicts: u32,
}
