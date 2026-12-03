//! Check the control database every few seconds, and read which locations there are, so health is current without a request.

use crate::platform::main::health::report_session_cut_offs::report_session_cut_offs;
use chrono::Utc;
use tokio::sync::watch;

use crate::health::constants::HEALTH_PROBE_INTERVAL;
use crate::health::main::control_cause::control_cause;
use crate::health::main::diagnose_pool_wait::diagnose_pool_wait;
use crate::health::main::log_cause::log_cause;
use crate::health::main::note_session_cut_off::note_session_cut_off;
use crate::health::models::{ControlCause, ServerHealth, StoredLocationReport};
use crate::store::errors::ControlError;
use crate::store::main::query_records::query_records;
use crate::store::main::{begin::begin, commit::commit};
use crate::store::models::{ControlStore, TransactionMode};

/// Probe `store` until `stopped` turns true, recording each result in `health`.
pub async fn probe_control_database(
    store: ControlStore,
    health: ServerHealth,
    mut stopped: watch::Receiver<bool>,
) {
    health.attach_store(&store);
    let mut failing = false;
    while !*stopped.borrow() {
        let mut diagnosed = false;
        let cut_off = match report_session_cut_offs(&store, &health).await {
            Ok(cut_off) => cut_off,
            Err(error) => {
                if let Some(cause) = control_cause(&error, (&Default::default(), false)) {
                    log_cause(None, &located(&store, &health, cause, &mut diagnosed).await);
                }
                true
            }
        };
        match active_locations(&store).await {
            Ok(locations) => {
                // The probe got a connection, so a refusal it learned earlier no longer explains a pool wait.
                health.note_pool_wait(None);
                if !cut_off {
                    health.control_succeeded(Utc::now());
                }
                health.locations_seen(locations);
                failing = false;
            }
            Err(error) => {
                if let Some(cause) = control_cause(&error, (&Default::default(), false)) {
                    let cause = located(&store, &health, cause, &mut diagnosed).await;
                    if cause.unavailable() {
                        health.control_failed(&cause, (Utc::now(), None));
                    }
                    if !failing {
                        log_cause(None, &cause);
                    }
                    failing = true;
                }
            }
        }
        tokio::select! {
            () = tokio::time::sleep(HEALTH_PROBE_INTERVAL) => {},
            changed = stopped.changed() => if changed.is_err() { break },
        }
    }
}

/// `cause` at this server's control database. The first pool wait in a round that ran out asks the database why with a connection of the probe's own: a pool whose slots are all connections being refused looks as full as one whose connections are all busy.
async fn located(
    store: &ControlStore,
    health: &ServerHealth,
    cause: ControlCause,
    diagnosed: &mut bool,
) -> ControlCause {
    if !*diagnosed && cause.waited_for_pool {
        *diagnosed = true;
        diagnose_pool_wait(store, health).await;
    }
    health.locate(cause)
}

/// Every active location with its instances' newest report. Unlike a page's read, the probe's own small read stopped at the statement limit says the database is struggling, so it is kept as a cut-off session for the next round to report.
async fn active_locations(store: &ControlStore) -> Result<Vec<StoredLocationReport>, ControlError> {
    let transaction = begin(store, TransactionMode::Read).await?;
    let (transaction, locations) = query_records(
        transaction,
        "SELECT l.location_id, l.name, \
         (SELECT MAX(i.last_seen_at) FROM sqb_location_instances i WHERE i.location_id=l.location_id) AS last_seen_at \
         FROM sqb_locations l WHERE l.archived_at IS NULL ORDER BY l.name",
        Vec::new(),
    )
    .await
    .inspect_err(|error| {
        if let ControlError::ReadTimedOut(error) = error {
            note_session_cut_off(store, error);
        }
    })?;
    commit(transaction).await?;
    Ok(locations)
}
