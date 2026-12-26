//! The fan-out store: every batch goes to the primary store, and to a sink on its own thread until the sink misses one or falls behind.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::records::models::{RecallRow, RowEnvelope};
use crate::schema::models::Table;
use crate::store::errors::{StoreError, StoreErrorKind};
use crate::store::models::{InsertOutcome, MaintenanceRequest};
use crate::store::types::{RecallStore, RecallStoreOpener};
use crate::writer::_helpers::delivery::LIVE_DELIVERIES;
use crate::writer::_helpers::queue::row_bytes;
use crate::writer::constants::{
    LIVE_SINK_CLOSE_MARGIN_MS, LIVE_SINK_MINIMUM_MS, LIVE_SINK_QUEUE_BATCHES, QUEUE_BYTE_CAPACITY,
};
use crate::writer::models::FanOutOpener;

/// A batch for the sink, the time its writes end by, and its bytes.
type SinkBatch = (Vec<RecallRow>, Instant, usize);

struct FanOutStore {
    primary: Box<dyn RecallStore>,
    /// Sends the sink its batches; `None` once the sink was stopped or has ended.
    feed: Mutex<Option<SyncSender<SinkBatch>>>,
    shared: Arc<SinkShared>,
    /// The latest batch's budget, which bounds the wait for the sink when the session ends.
    give_up: Mutex<Option<Instant>>,
    waited: AtomicBool,
}

/// What the fan-out store and its sink thread share.
#[derive(Default)]
struct SinkShared {
    /// Why the store stopped the sink, which the sink reports when it ends.
    stop: Mutex<Option<String>>,
    notices: Mutex<Vec<String>>,
    /// Bytes of the batches sent and not yet taken, held to the writer's own queue capacity.
    queued_bytes: AtomicUsize,
    finished: Mutex<bool>,
    wake: Condvar,
}

/// The sink: opened on its first batch, holding rows until its own batch fills, its window passes or the delivery rows come, and stopped at its first miss.
enum Sink {
    Pending {
        opener: Arc<dyn RecallStoreOpener>,
        envelope: RowEnvelope,
    },
    Open {
        store: Box<dyn RecallStore>,
        held: Vec<RecallRow>,
        since: Instant,
        batch: (usize, Duration),
    },
    Stopped,
}

fn guarded<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn stopped_notice(reason: &str) -> String {
    format!(
        "the live Recall copy to the target's store stopped ({reason}); the server's copy fills it in"
    )
}

/// Why the sink did not take a whole batch, if it did not.
fn missed(written: &Result<InsertOutcome, StoreError>) -> Option<String> {
    match written {
        Err(error) => Some(error.message.clone()),
        Ok(outcome) => outcome.failure.clone().or_else(|| {
            (!outcome.failed.is_empty()).then(|| "a table refused its rows".to_owned())
        }),
    }
}

/// Why the sink missed `rows`, if it did. Delivery rows go in their own insert after every other row is in, so a table refused alongside them never leaves the store holding delivery rows over a gap.
fn written(store: &dyn RecallStore, rows: Vec<RecallRow>, give_up: Instant) -> Option<String> {
    let (deliveries, others): (Vec<RecallRow>, Vec<RecallRow>) = rows
        .into_iter()
        .partition(|row| row.table == Table::Delivery);
    [others, deliveries]
        .into_iter()
        .filter(|rows| !rows.is_empty())
        .find_map(|rows| missed(&store.insert(&rows, give_up)))
}

/// Whether `give_up` leaves the sink less than its minimum.
fn short_of_time(give_up: Instant) -> bool {
    give_up.saturating_duration_since(Instant::now()) < Duration::from_millis(LIVE_SINK_MINIMUM_MS)
}

/// `sink` once it has seen `rows`, with the notices of a sink that stopped. The sink is opened, and a held batch written, only while `give_up` leaves it its minimum.
fn fed(sink: Sink, rows: &[RecallRow], give_up: Instant) -> (Sink, Vec<String>) {
    match sink {
        Sink::Stopped => (Sink::Stopped, Vec::new()),
        Sink::Pending { .. } if short_of_time(give_up) => (
            Sink::Stopped,
            vec![stopped_notice("too little time was left to open it")],
        ),
        Sink::Pending { opener, envelope } => match opener.open(&envelope, give_up) {
            Ok(store) => {
                let open = Sink::Open {
                    store,
                    held: Vec::new(),
                    since: Instant::now(),
                    batch: (opener.batch_rows(), opener.batch_window()),
                };
                fed(open, rows, give_up)
            }
            Err(error) => (Sink::Stopped, vec![stopped_notice(&error.message)]),
        },
        Sink::Open {
            mut store,
            mut held,
            since,
            batch,
        } => {
            held.extend_from_slice(rows);
            let due: bool = held.len() >= batch.0
                || since.elapsed() >= batch.1
                || rows.iter().any(|row| row.table == Table::Delivery);
            if !due {
                return (
                    Sink::Open {
                        store,
                        held,
                        since,
                        batch,
                    },
                    Vec::new(),
                );
            }
            let reason: Option<String> = if short_of_time(give_up) {
                Some("too little time was left to write to it".to_owned())
            } else {
                written(store.as_ref(), held, give_up)
            };
            if let Some(reason) = reason {
                let mut notices: Vec<String> = store.take_notices();
                notices.push(stopped_notice(&reason));
                store.close();
                return (Sink::Stopped, notices);
            }
            (
                Sink::Open {
                    store,
                    held: Vec::new(),
                    since: Instant::now(),
                    batch,
                },
                Vec::new(),
            )
        }
    }
}

/// Feed `sink` the batches it is sent until it stops, they end, or the store stops it, then close it and report how it ended.
fn run_sink(mut sink: Sink, batches: &Receiver<SinkBatch>, shared: &SinkShared) {
    for (rows, give_up, bytes) in batches {
        shared.queued_bytes.fetch_sub(bytes, Ordering::SeqCst);
        if matches!(sink, Sink::Stopped) || guarded(&shared.stop).is_some() {
            break;
        }
        let notices: Vec<String>;
        (sink, notices) = fed(sink, &rows, give_up);
        guarded(&shared.notices).extend(notices);
    }
    let mut notices: Vec<String> = Vec::new();
    let ended_itself: bool = matches!(sink, Sink::Stopped);
    if let Sink::Open { mut store, .. } = sink {
        notices = store.take_notices();
        store.close();
    }
    if let Some(reason) = guarded(&shared.stop).as_deref()
        && !ended_itself
    {
        notices.push(stopped_notice(reason));
    }
    guarded(&shared.notices).extend(notices);
    *guarded(&shared.finished) = true;
    shared.wake.notify_all();
}

impl FanOutStore {
    /// Let the sink finish what it was sent, waiting for it only until shortly before the latest batch's budget ends, so a slow sink never holds the session past it.
    fn finish_sink(&self) {
        if self.waited.swap(true, Ordering::SeqCst) {
            return;
        }
        drop(guarded(&self.feed).take());
        let margin = Duration::from_millis(LIVE_SINK_CLOSE_MARGIN_MS);
        let until: Instant = guarded(&self.give_up).map_or_else(
            || Instant::now() + margin,
            |give_up| give_up.checked_sub(margin).unwrap_or(give_up),
        );
        let finished = self
            .shared
            .wake
            .wait_timeout_while(
                guarded(&self.shared.finished),
                until.saturating_duration_since(Instant::now()),
                |finished| !*finished,
            )
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .0;
        if !*finished {
            drop(finished);
            guarded(&self.shared.stop)
                .get_or_insert_with(|| "it had not finished by the shutdown deadline".to_owned());
            guarded(&self.shared.notices).push(stopped_notice(
                "it had not finished by the shutdown deadline",
            ));
        }
    }
}

impl RecallStoreOpener for FanOutOpener {
    fn open(
        &self,
        envelope: &RowEnvelope,
        give_up: Instant,
    ) -> Result<Box<dyn RecallStore>, StoreError> {
        let primary: Box<dyn RecallStore> = self.primary.open(envelope, give_up)?;
        let shared: Arc<SinkShared> = Arc::new(SinkShared::default());
        let (sender, batches) = std::sync::mpsc::sync_channel::<SinkBatch>(LIVE_SINK_QUEUE_BATCHES);
        let sink = Sink::Pending {
            opener: Arc::clone(&self.sink),
            envelope: envelope.clone(),
        };
        let thread_shared: Arc<SinkShared> = Arc::clone(&shared);
        // Counted like the delivery thread, so a process never shuts its interpreter down under a sink still writing.
        LIVE_DELIVERIES.fetch_add(1, Ordering::SeqCst);
        let feed: Option<SyncSender<SinkBatch>> = match std::thread::Builder::new()
            .name("recall-live-sink".to_owned())
            .spawn(move || {
                run_sink(sink, &batches, &thread_shared);
                drop((batches, thread_shared));
                LIVE_DELIVERIES.fetch_sub(1, Ordering::SeqCst);
            }) {
            Ok(_) => Some(sender),
            Err(error) => {
                LIVE_DELIVERIES.fetch_sub(1, Ordering::SeqCst);
                guarded(&shared.notices).push(stopped_notice(&error.to_string()));
                *guarded(&shared.finished) = true;
                None
            }
        };
        Ok(Box::new(FanOutStore {
            primary,
            feed: Mutex::new(feed),
            shared,
            give_up: Mutex::default(),
            waited: AtomicBool::new(false),
        }))
    }

    fn take_information(&self) -> Vec<String> {
        let mut information: Vec<String> = self.primary.take_information();
        information.extend(self.sink.take_information());
        information
    }

    fn batch_rows(&self) -> usize {
        self.primary.batch_rows()
    }

    fn batch_window(&self) -> Duration {
        self.primary.batch_window()
    }
}

impl RecallStore for FanOutStore {
    fn insert(&self, rows: &[RecallRow], give_up: Instant) -> Result<InsertOutcome, StoreError> {
        let outcome: Result<InsertOutcome, StoreError> = self.primary.insert(rows, give_up);
        *guarded(&self.give_up) = Some(give_up);
        let mut feed = guarded(&self.feed);
        let sent: Option<Result<(), Option<&str>>> = feed.as_ref().map(|sender| match &outcome {
            Err(error) if error.kind == StoreErrorKind::Busy => {
                Err(Some("a batch to the server's store is being sent again"))
            }
            _ => {
                let bytes: usize = row_bytes(rows);
                let queued: usize = self.shared.queued_bytes.fetch_add(bytes, Ordering::SeqCst);
                let sent = if queued > 0 && queued + bytes > QUEUE_BYTE_CAPACITY {
                    Err(TrySendError::Full((Vec::new(), give_up, bytes)))
                } else {
                    sender.try_send((rows.to_vec(), give_up, bytes))
                };
                if sent.is_err() {
                    self.shared.queued_bytes.fetch_sub(bytes, Ordering::SeqCst);
                }
                match sent {
                    Ok(()) => Ok(()),
                    Err(TrySendError::Full(_)) => Err(Some("it fell behind the server's copy")),
                    Err(TrySendError::Disconnected(_)) => Err(None),
                }
            }
        });
        if let Some(Err(reason)) = sent {
            if let Some(reason) = reason {
                guarded(&self.shared.stop).get_or_insert_with(|| reason.to_owned());
            }
            *feed = None;
        }
        outcome
    }

    fn maintain(&self, request: &MaintenanceRequest) {
        self.primary.maintain(request);
    }

    fn take_notices(&mut self) -> Vec<String> {
        self.finish_sink();
        let mut notices: Vec<String> = self.primary.take_notices();
        notices.append(guarded(&self.shared.notices).as_mut());
        notices
    }

    fn close(&mut self) {
        self.primary.close();
        self.finish_sink();
    }
}
