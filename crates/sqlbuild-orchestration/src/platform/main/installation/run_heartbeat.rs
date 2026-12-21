//! A process that runs no platform maintenance, such as a standalone scheduler, still checks in as a server.

use tokio::sync::watch;

use crate::platform::_helpers::maintenance::watchdog::heartbeat;
use dagnet_server::health::models::ServerHealth;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// Records `server`'s heartbeat every 30 seconds until shutdown, riding out control database outages.
pub async fn run_heartbeat(
    store: &ControlStore,
    server: &ServerHealth,
    shutdown: watch::Receiver<bool>,
) -> Result<(), ControlError> {
    dagnet_server::platform::main::maintenance::run_heartbeat::run_heartbeat(
        store,
        |transaction, installation| heartbeat(transaction, installation, server),
        crate::health::main::log_server_line::log_server_line,
        shutdown,
    )
    .await
}
