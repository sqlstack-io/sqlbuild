//! A process that runs no platform maintenance, such as a standalone scheduler, still checks in as a server.

use std::time::Duration;

use tokio::sync::watch;
use uuid::Uuid;

use crate::platform::_helpers::maintenance::watchdog::heartbeat;
use dagnet_server::health::models::ServerHealth;
use dagnet_store::causes::main::control_outage::control_outage;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, TransactionMode};

/// Records `server`'s heartbeat every 30 seconds until shutdown, riding out control database outages.
pub async fn run_heartbeat(
    store: &ControlStore,
    server: &ServerHealth,
    mut shutdown: watch::Receiver<bool>,
) -> Result<(), ControlError> {
    while !*shutdown.borrow() {
        match check_in(store, server).await {
            Ok(()) => {}
            Err(ControlError::WriterBudgetExceeded(_)) => {
                crate::health::main::log_server_line::log_server_line(
                    "writer_budget_retry work=server_heartbeat",
                );
            }
            Err(error) if control_outage(&error) => {}
            Err(error) => return Err(error),
        }
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_secs(30)) => {},
            result = shutdown.changed() => { if result.is_err() { break; } },
        }
    }
    Ok(())
}

async fn check_in(store: &ControlStore, server: &ServerHealth) -> Result<(), ControlError> {
    let (transaction, rows) = query(
        begin(store, TransactionMode::Write).await?,
        "SELECT installation_id FROM sqb_installation WHERE singleton=1",
        vec![],
    )
    .await?;
    let row = rows
        .into_iter()
        .next()
        .ok_or_else(|| ControlError::Invalid("control store has no installation".into()))?;
    let installation_id = serde_json::from_value::<Uuid>(row["installation_id"].clone())
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    commit(heartbeat(transaction, installation_id, server).await?).await?;
    Ok(())
}
