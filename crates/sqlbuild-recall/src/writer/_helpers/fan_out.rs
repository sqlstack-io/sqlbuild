//! The fan-out store: every batch goes to the primary store, and to a sink until the sink misses one.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::records::models::{RecallRow, RowEnvelope};
use crate::schema::models::Table;
use crate::store::errors::{StoreError, StoreErrorKind};
use crate::store::models::{InsertOutcome, MaintenanceRequest};
use crate::store::types::{RecallStore, RecallStoreOpener};
use crate::writer::constants::LIVE_SINK_MINIMUM_MS;
use crate::writer::models::FanOutOpener;

struct FanOutStore {
    primary: Box<dyn RecallStore>,
    sink: Mutex<Sink>,
    notices: Mutex<Vec<String>>,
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

/// The notices of `sink` stopped because the primary store will be sent the same batch again, which the sink would then hold twice.
fn stopped(sink: Sink) -> Vec<String> {
    let mut notices: Vec<String> = match sink {
        Sink::Stopped => return Vec::new(),
        Sink::Pending { .. } => Vec::new(),
        Sink::Open { mut store, .. } => {
            let notices: Vec<String> = store.take_notices();
            store.close();
            notices
        }
    };
    notices.push(stopped_notice("a batch to the server's store is being sent again"));
    notices
}

/// Whether `give_up` leaves the sink less than its minimum.
fn short_of_time(give_up: Instant) -> bool {
    give_up.saturating_duration_since(Instant::now()) < Duration::from_millis(LIVE_SINK_MINIMUM_MS)
}

/// `sink` once it has seen `rows`, with the notices of a sink that stopped. The sink is opened, and a held batch written, only while `give_up` leaves it its minimum, so it never takes the time the primary store needs.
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
                missed(&store.insert(&held, give_up))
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

impl RecallStoreOpener for FanOutOpener {
    fn open(
        &self,
        envelope: &RowEnvelope,
        give_up: Instant,
    ) -> Result<Box<dyn RecallStore>, StoreError> {
        Ok(Box::new(FanOutStore {
            primary: self.primary.open(envelope, give_up)?,
            sink: Mutex::new(Sink::Pending {
                opener: Arc::clone(&self.sink),
                envelope: envelope.clone(),
            }),
            notices: Mutex::default(),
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
        let mut sink = guarded(&self.sink);
        let current: Sink = std::mem::replace(&mut *sink, Sink::Stopped);
        let (next, mut notices) = match &outcome {
            Err(error) if error.kind == StoreErrorKind::Busy => (Sink::Stopped, stopped(current)),
            _ => fed(current, rows, give_up),
        };
        *sink = next;
        guarded(&self.notices).append(&mut notices);
        outcome
    }

    fn maintain(&self, request: &MaintenanceRequest) {
        self.primary.maintain(request);
    }

    fn take_notices(&mut self) -> Vec<String> {
        let mut notices: Vec<String> = self.primary.take_notices();
        notices.append(guarded(&self.notices).as_mut());
        if let Sink::Open { store, .. } = &mut *guarded(&self.sink) {
            notices.extend(store.take_notices());
        }
        notices
    }

    fn close(&mut self) {
        self.primary.close();
        if let Sink::Open { mut store, .. } =
            std::mem::replace(&mut *guarded(&self.sink), Sink::Stopped)
        {
            store.close();
        }
    }
}
