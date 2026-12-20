//! Relay a host's committed changes from PostgreSQL LISTEN to its subscribers, through lost sessions and unreadable notifications.

use std::time::Duration;

use serde::de::DeserializeOwned;
use tokio::sync::broadcast;

use crate::causes::main::control_outage::control_outage;
use crate::store::_helpers::change_relay::watch_listener;
use crate::store::_helpers::listen_changes::listen_changes;
use crate::store::constants::CHANGE_RELISTEN_LONGEST;
use crate::store::errors::ControlError;
use crate::store::models::ControlStore;

/// Relays committed changes from PostgreSQL LISTEN to subscribers as the host's messages `M`, and never ends the server: a session that misses its own probe within `probe`'s deadline, an unreadable notification and a failed session each lead to a resync, and a failed session is replaced after a backoff.
pub async fn relay_changes<M>(
    store: ControlStore,
    (mut listener, sender): (Option<sqlx_postgres::PgListener>, broadcast::Sender<M>),
    (probe, resync): ((Duration, Duration), M),
) -> Result<(), ControlError>
where
    M: DeserializeOwned + Clone,
{
    let ControlStore::Postgres(pool) = store else {
        return std::future::pending().await;
    };
    let mut failures: u32 = 0;
    loop {
        let active = match listener.take() {
            Some(active) => active,
            None => {
                tokio::time::sleep(
                    Duration::from_secs(1u64 << failures.min(5)).min(CHANGE_RELISTEN_LONGEST),
                )
                .await;
                match listen_changes((&pool, pool.host.prefix)).await {
                    Ok(active) => {
                        let _ = sender.send(resync.clone());
                        active
                    }
                    Err(error) => {
                        if !control_outage(&error) {
                            eprintln!("Change notifications could not listen again: {error}");
                        }
                        failures = failures.saturating_add(1);
                        continue;
                    }
                }
            }
        };
        let (received, ended) = watch_listener(&pool, (active, &sender), (probe, &resync)).await;
        if let Some(reason) = ended {
            eprintln!("Change notifications are listening again because {reason}");
        }
        failures = if received {
            0
        } else {
            failures.saturating_add(1)
        };
    }
}
