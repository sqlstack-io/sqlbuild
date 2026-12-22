//! A process that runs no platform maintenance, such as a standalone scheduler, still checks in as a server.

use std::time::Duration;

use tokio::sync::watch;
use uuid::Uuid;

use dagnet_store::causes::main::control_outage::control_outage;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, ControlTransaction, TransactionMode};

/// Check in every 30 seconds until shutdown, riding out control database outages.
pub async fn run_heartbeat<F: Future<Output = Result<ControlTransaction, ControlError>>>(
    store: &ControlStore,
    heartbeat: impl Fn(ControlTransaction, Uuid) -> F,
    log: fn(&str),
    mut shutdown: watch::Receiver<bool>,
) -> Result<(), ControlError> {
    while !*shutdown.borrow() {
        match check_in(store, &heartbeat).await {
            Ok(()) => {}
            Err(ControlError::WriterBudgetExceeded(_)) => {
                log("writer_budget_retry work=server_heartbeat");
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

async fn check_in<F: Future<Output = Result<ControlTransaction, ControlError>>>(
    store: &ControlStore,
    heartbeat: impl Fn(ControlTransaction, Uuid) -> F,
) -> Result<(), ControlError> {
    let (transaction, rows) = query(
        begin(store, TransactionMode::Write).await?,
        "SELECT installation_id FROM {prefix}installation WHERE singleton=1",
        vec![],
    )
    .await?;
    let row = rows
        .into_iter()
        .next()
        .ok_or_else(|| ControlError::Invalid("control store has no installation".into()))?;
    let installation_id = serde_json::from_value::<Uuid>(row["installation_id"].clone())
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    commit(heartbeat(transaction, installation_id).await?).await?;
    Ok(())
}
