//! Check the control database every few seconds, and read which locations there are, so health is current without a request.

use chrono::Utc;
use tokio::sync::watch;

use crate::liveness::models::Liveness;
use dagnet_server::health::constants::HEALTH_PROBE_INTERVAL;
use dagnet_server::health::models::ServerHealth;
use dagnet_store::causes::main::control_cause::control_cause;
use dagnet_store::causes::main::log_cause::log_cause;

/// Probe `store` until `stopped` turns true, recording each result in `health`; a read the database doesn't answer in time counts as the database being unreachable.
pub async fn probe_control_database(
    store: impl Into<Liveness>,
    health: ServerHealth,
    mut stopped: watch::Receiver<bool>,
) {
    let store = store.into();
    store.attach(&health);
    let mut failing = false;
    while !*stopped.borrow() {
        match store.locations().await {
            Ok(locations) => {
                health.note_pool_wait(None);
                health.probe_succeeded(Utc::now());
                health.locations_seen(locations);
                failing = false;
            }
            Err(error) => {
                if let Some(found) = control_cause(&error, (&Default::default(), false)) {
                    if found.waited_for_pool {
                        store.diagnose(&health).await;
                    }
                    let cause = health.locate(found);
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
