use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use crate::records::models::{OutputChunk, OutputStream, RecallRow, RecallValue, RowEnvelope};
use crate::schema::models::Table;
use crate::settings::models::AuditEvidence;
use crate::store::errors::{StoreError, StoreErrorKind};
use crate::store::models::InsertOutcome;
use crate::store::types::{RecallStore, RecallStoreOpener};
use crate::writer::models::{
    DeliveryStream, Priority, ReplacedEvents, ReplacedOutput, SetupOutcome,
};
use crate::writer::types::{OutputReplacement, PendingLifecycleEvent};

/// What one recorded session left in the store.
#[derive(Debug, PartialEq)]
pub(crate) struct RecordedSession {
    pub(crate) setup: Option<SetupOutcome>,
    pub(crate) lost: (u64, u64),
    pub(crate) output_fully_delivered: bool,
    pub(crate) transcript: (Vec<u8>, bool),
    pub(crate) stdout: Vec<u8>,
    pub(crate) facts: Vec<Vec<RecallValue>>,
}

pub(crate) struct DisplacementTestCase {
    pub(crate) description: &'static str,
    pub(crate) capacity: usize,
    pub(crate) pushes: &'static [(DeliveryStream, Priority)],
    pub(crate) expected_dropped: Vec<(DeliveryStream, u64)>,
    pub(crate) expected_taken: Vec<DeliveryStream>,
}

pub(crate) struct ChunkingTestCase {
    pub(crate) description: &'static str,
    pub(crate) writes: Vec<(OutputStream, Vec<u8>)>,
    pub(crate) expected_chunks: Vec<[Option<RecallValue>; 3]>,
}

pub(crate) struct SessionTestCase {
    pub(crate) description: &'static str,
    pub(crate) output: Vec<(OutputStream, Vec<u8>)>,
    pub(crate) expected_session: RecordedSession,
}

pub(crate) struct UnwritableTestCase {
    pub(crate) description: &'static str,
    pub(crate) expected_permission_and_degraded: (bool, bool),
}

pub(crate) struct HeldLockTestCase {
    pub(crate) description: &'static str,
    pub(crate) shutdown_ms: u64,
    /// Either may be reported: the locked write and the shutdown deadline give up at the same instant.
    pub(crate) expected_degraded_reasons: &'static [&'static str],
}

pub(crate) struct CorruptStoreTestCase {
    pub(crate) description: &'static str,
    pub(crate) expected_notices: usize,
    pub(crate) expected_moved: bool,
    pub(crate) expected_rows: Vec<Vec<RecallValue>>,
}

pub(crate) struct ArtifactSizeTestCase {
    pub(crate) description: &'static str,
    pub(crate) length: usize,
    pub(crate) times: usize,
    pub(crate) expected_counts: (u64, u64, u64, Vec<Vec<RecallValue>>),
}

pub(crate) struct EventBuildTestCase {
    pub(crate) description: &'static str,
    pub(crate) events: Vec<&'static str>,
    pub(crate) expected_counts: (u64, u64, u64),
}

pub(crate) struct OutputDropTestCase {
    pub(crate) description: &'static str,
    pub(crate) capacity: usize,
    pub(crate) chunks: usize,
    pub(crate) expected_drops: (u64, Vec<Option<RecallValue>>),
}

pub(crate) struct CaptureLimitTestCase {
    pub(crate) description: &'static str,
    pub(crate) limit: Option<u64>,
    pub(crate) writes: Vec<(OutputStream, &'static [u8])>,
    pub(crate) expected_rows: Vec<[Option<RecallValue>; 6]>,
}

pub(crate) struct StoredWhileRunningTestCase {
    pub(crate) description: &'static str,
    pub(crate) heartbeat: std::time::Duration,
    pub(crate) wait: std::time::Duration,
    pub(crate) expected_rows: Vec<Vec<RecallValue>>,
}

pub(crate) struct ReplacementTestCase {
    pub(crate) description: &'static str,
    pub(crate) output: &'static [(OutputStream, &'static [u8])],
    /// How long discovery takes after the output is written, before the replacement is set.
    pub(crate) discovery: Duration,
    pub(crate) expected_transcript: &'static [u8],
    pub(crate) expected_accounting: Vec<Vec<RecallValue>>,
}

/// Publishes `keep…` chunks upper-cased, filters `drop…` chunks and fails on anything else.
#[derive(Debug)]
pub(crate) struct PrefixReplacement;

impl OutputReplacement for PrefixReplacement {
    fn replace(&self, chunk: &OutputChunk) -> ReplacedOutput {
        if chunk.data.starts_with(b"keep") {
            ReplacedOutput::Published(chunk.data.to_ascii_uppercase())
        } else if chunk.data.starts_with(b"drop") {
            ReplacedOutput::Filtered
        } else {
            ReplacedOutput::Failed
        }
    }
}

pub(crate) struct PartialInsertTestCase {
    pub(crate) description: &'static str,
    pub(crate) failing: Table,
    /// `(accepted, delivered, failed)` of the events and output streams.
    pub(crate) expected_counts: [(u64, u64, u64); 2],
}

/// A hosted store whose insert into `failing` fails while the batch's other tables are written.
#[derive(Debug)]
pub(crate) struct PartialStore {
    pub(crate) failing: Table,
}

impl RecallStore for PartialStore {
    fn insert(&self, rows: &[RecallRow], _give_up: Instant) -> Result<InsertOutcome, StoreError> {
        let failing: bool = rows.iter().any(|row| row.table == self.failing);
        Ok(InsertOutcome {
            failed: if failing {
                vec![self.failing]
            } else {
                Vec::new()
            },
            failure: failing.then(|| "the insert was refused".to_owned()),
            ..InsertOutcome::default()
        })
    }
}

impl RecallStoreOpener for PartialStore {
    fn open(
        &self,
        _envelope: &RowEnvelope,
        _give_up: Instant,
    ) -> Result<Box<dyn RecallStore>, StoreError> {
        Ok(Box::new(Self {
            failing: self.failing,
        }))
    }

    fn batch_rows(&self) -> usize {
        1_000
    }

    fn batch_window(&self) -> Duration {
        Duration::from_millis(10)
    }
}

pub(crate) struct EarlyBatchTestCase {
    pub(crate) description: &'static str,
    pub(crate) written_bytes: usize,
    pub(crate) expected_minimum_sent_bytes: usize,
    pub(crate) expected_dropped: u64,
}

/// What an [`OutputBytesStore`] has received: its inserts and the output bytes in them.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ReceivedOutput {
    pub(crate) inserts: usize,
    pub(crate) output_bytes: usize,
}

/// A hosted store with a batch window far longer than any test, counting the inserts and output bytes it receives.
#[derive(Clone, Debug, Default)]
pub(crate) struct OutputBytesStore {
    pub(crate) received: Arc<(Mutex<ReceivedOutput>, Condvar)>,
}

impl OutputBytesStore {
    /// What the store has received once `done` holds, woken by each insert; after `bound` without it, what it has so far.
    pub(crate) fn received_once(
        &self,
        bound: Duration,
        done: impl Fn(&ReceivedOutput) -> bool,
    ) -> ReceivedOutput {
        let (received, inserted) = &*self.received;
        let received = received
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *inserted
            .wait_timeout_while(received, bound, |received| !done(received))
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .0
    }
}

impl RecallStore for OutputBytesStore {
    fn insert(&self, rows: &[RecallRow], _give_up: Instant) -> Result<InsertOutcome, StoreError> {
        let bytes: usize = rows
            .iter()
            .filter(|row| row.table == Table::Output)
            .map(|row| match row.value("data") {
                Some(RecallValue::Blob(data)) => data.len(),
                _ => 0,
            })
            .sum();
        let (received, inserted) = &*self.received;
        let mut received = received
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        received.inserts += 1;
        received.output_bytes += bytes;
        inserted.notify_all();
        Ok(InsertOutcome::default())
    }
}

impl RecallStoreOpener for OutputBytesStore {
    fn open(
        &self,
        _envelope: &RowEnvelope,
        _give_up: Instant,
    ) -> Result<Box<dyn RecallStore>, StoreError> {
        Ok(Box::new(self.clone()))
    }

    fn batch_rows(&self) -> usize {
        1_000_000
    }

    fn batch_window(&self) -> Duration {
        Duration::from_secs(600)
    }
}

pub(crate) struct DiscoveryTestCase {
    pub(crate) description: &'static str,
    pub(crate) wait: Duration,
    pub(crate) expected_rows: Vec<Vec<RecallValue>>,
}

pub(crate) struct HeldHeartbeatTestCase {
    pub(crate) description: &'static str,
    pub(crate) after_context: bool,
    /// Stored heartbeat counts before and after discovery ends.
    pub(crate) expected_heartbeats: [[i64; 3]; 2],
}

pub(crate) struct PendingEventTestCase {
    pub(crate) description: &'static str,
    /// How many copies of the event each replacement publishes; `None` when it fails.
    pub(crate) copies: Vec<Option<usize>>,
    /// `(accepted, delivered, filtered, failed)` of the events stream.
    pub(crate) expected_counts: (u64, u64, u64, u64),
}

/// A lifecycle event whose replacement publishes `copies` distinct copies of it, or fails.
#[derive(Debug)]
pub(crate) struct CopyingReplacement {
    pub(crate) index: usize,
    pub(crate) copies: Option<usize>,
}

impl PendingLifecycleEvent for CopyingReplacement {
    fn replace(self: Box<Self>) -> ReplacedEvents {
        let Some(copies) = self.copies else {
            return ReplacedEvents::Failed;
        };
        ReplacedEvents::Published(
            (0..copies)
                .map(|copy| {
                    serde_json::from_str(&format!(
                        r#"{{"event_id":"e{}-{copy}","event_type":"run_started","schema_version":2,
                        "producer":"sqlbuild","producer_version":"1",
                        "occurred_at":"2026-10-19T00:00:01.000000Z","invocation_id":"pending",
                        "payload":{{}}}}"#,
                        self.index
                    ))
                    .expect("the fixture is a JSON object")
                })
                .collect(),
        )
    }
}

pub(crate) struct CoreReleaseStoreTestCase {
    pub(crate) description: &'static str,
    pub(crate) write: fn(&std::path::Path),
    pub(crate) expected_rows: Vec<Vec<RecallValue>>,
}

pub(crate) struct ReplacementOrderTestCase {
    pub(crate) description: &'static str,
    pub(crate) priorities: Vec<Priority>,
    pub(crate) expected_order: Vec<usize>,
}

/// A lifecycle event that records when its replacement runs and keeps nothing.
#[derive(Debug)]
pub(crate) struct RecordingReplacement {
    pub(crate) index: usize,
    pub(crate) seen: std::sync::Arc<std::sync::Mutex<Vec<usize>>>,
}

impl PendingLifecycleEvent for RecordingReplacement {
    fn replace(self: Box<Self>) -> ReplacedEvents {
        self.seen
            .lock()
            .expect("the record is not poisoned")
            .push(self.index);
        ReplacedEvents::Published(Vec::new())
    }
}

pub(crate) struct CreationNoticeTestCase {
    pub(crate) description: &'static str,
    /// The failure of each open after the first creates the database; `None` opens the store.
    pub(crate) failures: Vec<Option<StoreErrorKind>>,
    pub(crate) expected_information: Vec<String>,
    pub(crate) expected_permission_denied: bool,
}

/// A hosted store whose first open creates its database, then fails or opens as `failures` say.
#[derive(Debug, Default)]
pub(crate) struct CreatingStore {
    pub(crate) failures: Vec<Option<StoreErrorKind>>,
    pub(crate) attempts: Mutex<usize>,
    pub(crate) information: Mutex<Vec<String>>,
}

impl RecallStoreOpener for CreatingStore {
    fn open(
        &self,
        _envelope: &RowEnvelope,
        _give_up: Instant,
    ) -> Result<Box<dyn RecallStore>, StoreError> {
        let mut attempts = self
            .attempts
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let attempt: usize = *attempts;
        *attempts += 1;
        if attempt == 0 {
            self.information
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push("created database `history`".to_owned());
        }
        match self.failures.get(attempt).copied().flatten() {
            Some(kind) => Err(StoreError {
                kind,
                message: "the store could not be set up".to_owned(),
            }),
            None => Ok(Box::new(OutputBytesStore::default())),
        }
    }

    fn take_information(&self) -> Vec<String> {
        std::mem::take(
            &mut *self
                .information
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        )
    }

    fn batch_rows(&self) -> usize {
        1_000
    }

    fn batch_window(&self) -> Duration {
        Duration::from_millis(10)
    }
}

pub(crate) struct AuditEvidenceTestCase {
    pub(crate) description: &'static str,
    pub(crate) audit_evidence: AuditEvidence,
    pub(crate) expected_rows: Vec<Vec<RecallValue>>,
}

pub(crate) struct StatementFoldTestCase {
    pub(crate) description: &'static str,
    pub(crate) expected_rows: Vec<Vec<RecallValue>>,
}

pub(crate) struct FailedStatementTestCase {
    pub(crate) description: &'static str,
    pub(crate) expected_rows: Vec<Vec<RecallValue>>,
}

pub(crate) struct SlowFinalRowsTestCase {
    pub(crate) description: &'static str,
    pub(crate) shutdown: Duration,
    /// How long the store takes to accept the final delivery rows.
    pub(crate) final_rows_delay: Duration,
    pub(crate) expected_flush_complete: bool,
}

/// A hosted store whose final delivery rows take `delay`, giving up at the deadline like HTTP.
#[derive(Clone, Debug)]
pub(crate) struct SlowFinalRowsStore {
    pub(crate) delay: Duration,
    /// The deadline the store was given for the final delivery rows.
    pub(crate) final_give_up: Arc<Mutex<Option<Instant>>>,
}

impl RecallStore for SlowFinalRowsStore {
    fn insert(&self, rows: &[RecallRow], give_up: Instant) -> Result<InsertOutcome, StoreError> {
        if !rows.iter().any(|row| row.table == Table::Delivery) {
            return Ok(InsertOutcome::default());
        }
        *self
            .final_give_up
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(give_up);
        let answered: Instant = Instant::now() + self.delay;
        std::thread::sleep(
            answered
                .min(give_up)
                .saturating_duration_since(Instant::now()),
        );
        if answered > give_up {
            return Err(StoreError::new(
                StoreErrorKind::Busy,
                "the deadline expired",
            ));
        }
        Ok(InsertOutcome::default())
    }
}

impl RecallStoreOpener for SlowFinalRowsStore {
    fn open(
        &self,
        _envelope: &RowEnvelope,
        _give_up: Instant,
    ) -> Result<Box<dyn RecallStore>, StoreError> {
        Ok(Box::new(self.clone()))
    }

    fn batch_rows(&self) -> usize {
        1_000
    }

    fn batch_window(&self) -> Duration {
        Duration::from_millis(10)
    }
}

/// A store holding some invocations' headers and some invocations' delivery rows, and the IDs it counts as delivered.
pub(crate) struct DeliveredPartsTestCase {
    pub(crate) description: &'static str,
    pub(crate) headers: &'static [usize],
    pub(crate) deliveries: &'static [usize],
    pub(crate) expected_delivered: &'static [&'static str],
}

pub(crate) struct DeliveredLookupTestCase {
    pub(crate) description: &'static str,
    pub(crate) stored: usize,
    pub(crate) asked: usize,
    pub(crate) expected_held: usize,
    /// SQLite VM instructions the lookup may take; a scan of the stored rows takes many times more.
    pub(crate) expected_instructions_at_most: u64,
}

/// What a fanned-out session left: delivery rows in the primary and the sink, the sink's invocation headers, flush completeness, and stopped-sink notices.
#[derive(Debug, PartialEq)]
pub(crate) struct FannedOut {
    pub(crate) primary_delivery_rows: usize,
    pub(crate) sink_delivery_rows: usize,
    pub(crate) sink_headers: usize,
    pub(crate) flush_complete: bool,
    pub(crate) stopped_notices: usize,
    pub(crate) closed_within_budget: bool,
}

pub(crate) struct FanOutTestCase {
    pub(crate) description: &'static str,
    pub(crate) primary: ScriptedStore,
    pub(crate) sink: ScriptedStore,
    pub(crate) expected_fan_out: FannedOut,
}

/// A scripted store's insert attempts and the tables of the rows it wrote.
pub(crate) type Received = (usize, Vec<Table>);

/// A hosted store that fails to open when `unreachable`, refuses its first `refused` inserts, for good when `lasting` and otherwise to be retried, takes `delay` over each insert, reports `refused_table` failed in any insert holding its rows, and records the tables of every row it writes.
#[derive(Clone, Debug, Default)]
pub(crate) struct ScriptedStore {
    pub(crate) unreachable: bool,
    pub(crate) refused: usize,
    pub(crate) lasting: bool,
    pub(crate) delay: Duration,
    pub(crate) refused_table: Option<Table>,
    /// Insert attempts and the tables of accepted rows, woken by each attempt.
    pub(crate) received: Arc<(Mutex<Received>, Condvar)>,
}

impl ScriptedStore {
    /// The store's attempts and accepted tables once it has seen an insert, or after `bound` without one.
    pub(crate) fn after_first_insert(&self, bound: Duration) -> (usize, Vec<Table>) {
        let (received, inserted) = &*self.received;
        let received = received
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        inserted
            .wait_timeout_while(received, bound, |(attempts, _)| *attempts == 0)
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .0
            .clone()
    }
}

impl RecallStore for ScriptedStore {
    fn insert(&self, rows: &[RecallRow], _give_up: Instant) -> Result<InsertOutcome, StoreError> {
        std::thread::sleep(self.delay);
        let (received, inserted) = &*self.received;
        let mut received = received
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        received.0 += 1;
        inserted.notify_all();
        if received.0 <= self.refused {
            let kind: StoreErrorKind = if self.lasting {
                StoreErrorKind::Other
            } else {
                StoreErrorKind::Busy
            };
            return Err(StoreError::new(kind, "the insert timed out"));
        }
        received.1.extend(
            rows.iter()
                .map(|row| row.table)
                .filter(|table| Some(*table) != self.refused_table),
        );
        let failed: Vec<Table> = self
            .refused_table
            .filter(|refused| rows.iter().any(|row| row.table == *refused))
            .into_iter()
            .collect();
        Ok(InsertOutcome {
            failure: failed
                .first()
                .map(|table| format!("{table:?} refused its rows")),
            failed,
            ..InsertOutcome::default()
        })
    }
}

impl RecallStoreOpener for ScriptedStore {
    fn open(
        &self,
        _envelope: &RowEnvelope,
        _give_up: Instant,
    ) -> Result<Box<dyn RecallStore>, StoreError> {
        if self.unreachable {
            return Err(StoreError::new(
                StoreErrorKind::Busy,
                "the store is unreachable",
            ));
        }
        Ok(Box::new(self.clone()))
    }

    fn batch_rows(&self) -> usize {
        1_000
    }

    fn batch_window(&self) -> Duration {
        Duration::from_millis(10)
    }
}
