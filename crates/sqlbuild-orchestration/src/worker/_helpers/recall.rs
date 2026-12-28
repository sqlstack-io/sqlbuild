//! Reuse the native delivery thread and accounting over claim-scoped HTTP, without Python.

use std::sync::Arc;
use std::time::{Duration, Instant};

use sqlbuild_recall::records::models::{RecallRow, RowEnvelope};
use sqlbuild_recall::schema::main::table_spec::table_spec;
use sqlbuild_recall::schema::models::Table;
use sqlbuild_recall::store::errors::{StoreError, StoreErrorKind};
use sqlbuild_recall::store::models::InsertOutcome;
use sqlbuild_recall::store::types::{RecallStore, RecallStoreOpener};
use sqlbuild_recall::writer::constants::{BATCH_ROWS, BATCH_WINDOW_MS};
use sqlbuild_recall::writer::models::{FanOutOpener, SessionStore};

use crate::run_output::models::{RecallBatch, RecallRecord};
use crate::runs::constants::RECALL_BATCH_ROWS;
use crate::runs::main::execution::worker_sink_envelope::worker_sink_envelope;
use crate::runs::main::execution::worker_sink_row::worker_sink_row;
use crate::runs::models::{RunCommand, RunExecution};
use crate::worker::models::WorkerClient;
use dagnet_api::api::constants::BODY_BYTES;

#[derive(Debug)]
struct WorkerRecallOpener(WorkerClient);

/// Opens `sink` under the server's envelope for the claim, read once from the run's execution, so its rows carry the identities the server stores.
#[derive(Debug)]
struct ClaimedSinkOpener {
    client: WorkerClient,
    sink: Arc<dyn RecallStoreOpener>,
}

/// A sink whose rows are rewritten as the server rewrites the worker's rows of a run of `command`.
struct ClaimedSinkStore {
    store: Box<dyn RecallStore>,
    envelope: RowEnvelope,
    command: RunCommand,
}

struct WorkerRecallStore {
    runtime: tokio::runtime::Runtime,
    client: WorkerClient,
    invocation_id: String,
}

fn failure(message: impl Into<String>, retryable: bool) -> StoreError {
    StoreError {
        kind: if retryable {
            StoreErrorKind::Busy
        } else {
            StoreErrorKind::Other
        },
        message: message.into(),
    }
}

fn transport_record(row: &RecallRow) -> RecallRecord {
    RecallRecord {
        table: row.table,
        values: table_spec(row.table)
            .columns
            .iter()
            .filter_map(|column| {
                let value = row.value(column.name)?;
                Some((column.name.to_owned(), value.clone()))
            })
            .collect(),
    }
}

impl WorkerClient {
    /// Pass this to the native Recall session; all delivery finishes before terminal reporting.
    #[must_use]
    pub fn recall_store(&self) -> SessionStore {
        SessionStore::Hosted(Arc::new(WorkerRecallOpener(self.clone())))
    }

    /// `recall_store`, also writing every batch to `sink` under the identities the server stores, until the sink misses one; the server's copy decides each outcome.
    #[must_use]
    pub fn recall_store_with_sink(&self, sink: Arc<dyn RecallStoreOpener>) -> SessionStore {
        SessionStore::Hosted(Arc::new(FanOutOpener {
            primary: Arc::new(WorkerRecallOpener(self.clone())),
            sink: Arc::new(ClaimedSinkOpener {
                client: self.clone(),
                sink,
            }),
        }))
    }

    /// The server owns common envelope columns and recomputes each row's content hash.
    pub async fn publish_recall(
        &self,
        batch: &RecallBatch,
    ) -> Result<InsertOutcome, crate::worker::errors::WorkerError> {
        Ok(self.0.recall(batch).await?)
    }
}

impl RecallStoreOpener for WorkerRecallOpener {
    fn open(
        &self,
        envelope: &RowEnvelope,
        give_up: Instant,
    ) -> Result<Box<dyn RecallStore>, StoreError> {
        let (runtime, client) = independent(&self.0, give_up)?;
        Ok(Box::new(WorkerRecallStore {
            runtime,
            client,
            invocation_id: envelope.invocation_id.clone(),
        }))
    }

    fn batch_rows(&self) -> usize {
        BATCH_ROWS
    }

    fn batch_window(&self) -> Duration {
        Duration::from_millis(BATCH_WINDOW_MS)
    }
}

/// A runtime and HTTP client of the delivery thread's own, once `give_up` has not passed.
fn independent(
    client: &WorkerClient,
    give_up: Instant,
) -> Result<(tokio::runtime::Runtime, WorkerClient), StoreError> {
    if Instant::now() >= give_up {
        return Err(failure("Recall delivery deadline expired", true));
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| failure("Recall delivery runtime could not start", false))?;
    let client = {
        let _entered = runtime.enter();
        WorkerClient(
            client
                .0
                .independent()
                .map_err(|_| failure("Recall HTTP client could not start", false))?,
        )
    };
    Ok((runtime, client))
}

impl RecallStoreOpener for ClaimedSinkOpener {
    fn open(
        &self,
        envelope: &RowEnvelope,
        give_up: Instant,
    ) -> Result<Box<dyn RecallStore>, StoreError> {
        let (runtime, client) = independent(&self.client, give_up)?;
        let execution: RunExecution = runtime
            .block_on(async {
                tokio::time::timeout_at(tokio::time::Instant::from_std(give_up), client.execution())
                    .await
            })
            .map_err(|_| failure("Recall delivery deadline expired", true))?
            .map_err(|error| failure(error.to_string(), error.retryable()))?;
        let claimed_at = execution
            .claimed_at
            .ok_or_else(|| failure("the server does not report when the run was claimed", false))?;
        let claimed: RowEnvelope = worker_sink_envelope(
            execution.claim.claim_id,
            (claimed_at, execution.sqb_version),
            &envelope.invocation_id,
        );
        Ok(Box::new(ClaimedSinkStore {
            store: self.sink.open(&claimed, give_up)?,
            envelope: claimed,
            command: execution.claim.request.command,
        }))
    }

    fn take_information(&self) -> Vec<String> {
        self.sink.take_information()
    }

    fn batch_rows(&self) -> usize {
        self.sink.batch_rows()
    }

    fn batch_window(&self) -> Duration {
        self.sink.batch_window()
    }
}

impl RecallStore for ClaimedSinkStore {
    fn insert(&self, rows: &[RecallRow], give_up: Instant) -> Result<InsertOutcome, StoreError> {
        let claimed: Vec<RecallRow> = rows
            .iter()
            .map(|row| worker_sink_row((&self.envelope, self.command), &transport_record(row)))
            .collect::<Result<_, _>>()
            .map_err(|error| failure(error.to_string(), false))?;
        self.store.insert(&claimed, give_up)
    }

    fn take_notices(&mut self) -> Vec<String> {
        self.store.take_notices()
    }

    fn close(&mut self) {
        self.store.close();
    }
}

/// Native materialization emits content/reference pairs, whose proof stays in one HTTP request.
impl RecallStore for WorkerRecallStore {
    fn insert(&self, rows: &[RecallRow], give_up: Instant) -> Result<InsertOutcome, StoreError> {
        if Instant::now() >= give_up {
            return Err(failure("Recall delivery deadline expired", true));
        }
        let mut batch = RecallBatch {
            invocation_id: self.invocation_id.clone(),
            records: Vec::new(),
        };
        let base_bytes = serde_json::to_vec(&batch)
            .map_err(|_| failure("Recall batch could not be encoded", false))?
            .len();
        self.runtime.block_on(async {
            let mut result = InsertOutcome::default();
            let mut bytes = base_bytes;
            let mut offset = 0;
            while offset < rows.len() {
                if Instant::now() >= give_up {
                    return Err(failure("Recall delivery deadline expired", true));
                }
                let paired = rows[offset].table == Table::Artifacts
                    && rows.get(offset + 1).is_some_and(|next| {
                        next.table == Table::ArtifactRefs
                            && next.value("digest") == rows[offset].value("digest")
                    });
                let end = offset + if paired { 2 } else { 1 };
                let records = rows[offset..end]
                    .iter()
                    .map(transport_record)
                    .collect::<Vec<_>>();
                let added = serde_json::to_vec(&records)
                    .map_err(|_| failure("Recall records could not be encoded", false))?
                    .len()
                    - 2;
                if base_bytes + added > BODY_BYTES {
                    return Err(failure("Recall record exceeds the HTTP body limit", false));
                }
                if !batch.records.is_empty()
                    && (batch.records.len() + records.len() > RECALL_BATCH_ROWS
                        || bytes + added + 1 > BODY_BYTES)
                {
                    (batch, result) = self.flush(batch, result, give_up).await?;
                    bytes = base_bytes;
                }
                bytes += added + usize::from(!batch.records.is_empty());
                batch.records.extend(records);
                offset = end;
            }
            if !batch.records.is_empty() || rows.is_empty() {
                (_, result) = self.flush(batch, result, give_up).await?;
            }
            result.delivered.sort_by_key(|(table, _)| *table);
            Ok(result)
        })
    }
}

impl WorkerRecallStore {
    async fn flush(
        &self,
        mut batch: RecallBatch,
        mut result: InsertOutcome,
        give_up: Instant,
    ) -> Result<(RecallBatch, InsertOutcome), StoreError> {
        let outcome = tokio::time::timeout_at(
            tokio::time::Instant::from_std(give_up),
            self.client.publish_recall(&batch),
        )
        .await
        .map_err(|_| failure("Recall delivery deadline expired", true))?
        .map_err(|error| failure(error.to_string(), error.retryable()))?;
        for (table, count) in outcome.delivered {
            if let Some((_, previous)) = result
                .delivered
                .iter_mut()
                .find(|(found, _)| *found == table)
            {
                *previous += count;
            } else {
                result.delivered.push((table, count));
            }
        }
        result.conflicts.extend(outcome.conflicts);
        result.failed.extend(outcome.failed);
        result.failure = result.failure.take().or(outcome.failure);
        batch.records.clear();
        Ok((batch, result))
    }
}
