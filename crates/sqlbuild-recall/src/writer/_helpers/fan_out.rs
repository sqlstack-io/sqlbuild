//! The fan-out store: every batch goes to the primary store, and to a sink until the sink misses one.

use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::records::models::{RecallRow, RowEnvelope};
use crate::store::errors::StoreError;
use crate::store::models::{InsertOutcome, MaintenanceRequest};
use crate::store::types::{RecallStore, RecallStoreOpener};
use crate::writer::models::FanOutOpener;

struct FanOutStore {
    primary: Box<dyn RecallStore>,
    sink: Mutex<Option<Box<dyn RecallStore>>>,
    notices: Mutex<Vec<String>>,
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

impl RecallStoreOpener for FanOutOpener {
    fn open(
        &self,
        envelope: &RowEnvelope,
        give_up: Instant,
    ) -> Result<Box<dyn RecallStore>, StoreError> {
        let primary: Box<dyn RecallStore> = self.primary.open(envelope, give_up)?;
        let (sink, notices) = match self.sink.open(envelope, give_up) {
            Ok(sink) => (Some(sink), Vec::new()),
            Err(error) => (None, vec![stopped_notice(&error.message)]),
        };
        Ok(Box::new(FanOutStore {
            primary,
            sink: Mutex::new(sink),
            notices: Mutex::new(notices),
        }))
    }

    fn take_information(&self) -> Vec<String> {
        let mut information: Vec<String> = self.primary.take_information();
        information.extend(self.sink.take_information());
        information
    }

    fn batch_rows(&self) -> usize {
        self.primary.batch_rows().min(self.sink.batch_rows())
    }

    fn batch_window(&self) -> Duration {
        self.primary.batch_window().min(self.sink.batch_window())
    }
}

impl RecallStore for FanOutStore {
    fn insert(&self, rows: &[RecallRow], give_up: Instant) -> Result<InsertOutcome, StoreError> {
        let outcome: InsertOutcome = self.primary.insert(rows, give_up)?;
        let mut sink = guarded(&self.sink);
        let reason: Option<String> = sink
            .as_ref()
            .and_then(|store| missed(&store.insert(rows, give_up)));
        if let Some(reason) = reason {
            if let Some(mut store) = sink.take() {
                store.close();
            }
            guarded(&self.notices).push(stopped_notice(&reason));
        }
        Ok(outcome)
    }

    fn maintain(&self, request: &MaintenanceRequest) {
        self.primary.maintain(request);
    }

    fn take_notices(&mut self) -> Vec<String> {
        let mut notices: Vec<String> = self.primary.take_notices();
        notices.append(guarded(&self.notices).as_mut());
        if let Some(store) = guarded(&self.sink).as_mut() {
            notices.extend(store.take_notices());
        }
        notices
    }

    fn close(&mut self) {
        self.primary.close();
        if let Some(mut store) = guarded(&self.sink).take() {
            store.close();
        }
    }
}
