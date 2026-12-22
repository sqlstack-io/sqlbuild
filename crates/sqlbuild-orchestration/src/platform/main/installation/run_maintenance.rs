//! One maintenance role per server: health alerts, WAL resets, retention and SQLite space reclamation.

use tokio::sync::watch;

use crate::platform::_helpers::maintenance::retention::retain;
use crate::platform::_helpers::maintenance::watchdog::scan_health;
use crate::platform::models::RetentionPolicies;
use crate::webhooks::models::{Webhook, WebhookSource};
use dagnet_server::health::models::ServerHealth;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// Only this server's security-audit sinks acknowledge; `report` hears each new retained count.
pub async fn run_maintenance(
    (store, server): (&ControlStore, &ServerHealth),
    (retention, sinks): (RetentionPolicies, &[Webhook]),
    (report, shutdown): (impl Fn(i64), watch::Receiver<bool>),
) -> Result<(), ControlError> {
    let sinks: Vec<String> = sinks
        .iter()
        .filter(|sink| matches!(sink.source, WebhookSource::SecurityAudit))
        .map(|sink| sink.sink_id.clone())
        .collect();
    let stop = shutdown.clone();
    dagnet_server::platform::main::maintenance::run_maintenance::run_maintenance(
        store,
        || scan_health(store, (server, retention.run_logs), &stop),
        || retain(store, retention.clone(), &sinks),
        (
            report,
            crate::health::main::log_server_line::log_server_line,
            shutdown,
        ),
    )
    .await
}
