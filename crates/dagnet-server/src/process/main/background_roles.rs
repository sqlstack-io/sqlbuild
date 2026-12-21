//! Keep database probes, notifications and the host's refresh task off the accept loop.
use crate::api::constants::{CHANGE_PROBE_DEADLINE, CHANGE_PROBE_INTERVAL};
use crate::api::models::ChangeMessage;
use crate::health::main::probe_control_database::probe_control_database;
use crate::health::models::ServerHealth;
use crate::health::types::ControlProbe;
use crate::process::main::_monitor_sessions::monitor_sessions;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::relay_changes::relay_changes;
use dagnet_store::store::models::{ControlStore, ControlTransaction};
use dagnet_store::store_notes::models::SessionCutOff;
use uuid::Uuid;

/// Dropping the set stops all roles, including the independent cutoff reporter.
pub fn background_roles<T, F>(
    (store, listener_changes, sender): (
        ControlStore,
        Option<sqlx_postgres::PgListener>,
        tokio::sync::broadcast::Sender<ChangeMessage<T>>,
    ),
    (health, stopped, liveness): (
        ServerHealth,
        tokio::sync::watch::Receiver<bool>,
        impl ControlProbe + 'static,
    ),
    refresh: impl Future<Output = ()> + Send + 'static,
    observe: fn(ControlTransaction, Uuid, &SessionCutOff) -> F,
) -> tokio::task::JoinSet<Result<(), ControlError>>
where
    T: serde::de::DeserializeOwned + Clone + Send + Sync + 'static,
    F: Future<Output = Result<ControlTransaction, ControlError>> + Send + 'static,
{
    let probe = probe_control_database(liveness, health.clone(), stopped.clone());
    let mut roles = tokio::task::JoinSet::new();
    roles.spawn(monitor_sessions(store.clone(), health, stopped, observe));
    roles.spawn(relay_changes(
        store,
        (listener_changes, sender),
        (
            (CHANGE_PROBE_INTERVAL, CHANGE_PROBE_DEADLINE),
            ChangeMessage::Resync,
        ),
    ));
    roles.spawn(async move {
        refresh.await;
        Ok(())
    });
    roles.spawn(async move {
        probe.await;
        Ok(())
    });
    roles
}
