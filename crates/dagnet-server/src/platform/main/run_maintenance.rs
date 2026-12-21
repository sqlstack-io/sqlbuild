//! One maintenance role per server: health alerts, WAL resets, retention and SQLite space reclamation.

use std::time::{Duration, Instant};

use tokio::sync::watch;

use crate::health::main::reclaim_sqlite_space::reclaim_sqlite_space;
use crate::health::main::wal_checkpoint::wal_checkpoint;
use dagnet_store::causes::main::control_outage::control_outage;
use dagnet_store::causes::main::log_statement_timeout::log_statement_timeout;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

use crate::platform::constants::MAINTENANCE_INTERVAL;
/// Run the host scans between checkpoints, retrying transient outages on the next pass.
pub async fn run_maintenance<
    S: Future<Output = Result<(), ControlError>>,
    R: Future<Output = Result<i64, ControlError>>,
>(
    store: &ControlStore,
    scan_health: impl Fn() -> S,
    retain: impl Fn() -> R,
    (report, log, mut shutdown): (impl Fn(i64), fn(&str), watch::Receiver<bool>),
) -> Result<(), ControlError> {
    let mut reported = 0;
    let mut retained_at: Option<Instant> = None;
    while !*shutdown.borrow() {
        match scan_health().await {
            Ok(()) => {}
            Err(error) if waited_out(log, "health_scan", &error) => {}
            Err(error) => return Err(error),
        }
        if retained_at.is_none_or(|at| at.elapsed() >= Duration::from_secs(60)) {
            match retain().await {
                Ok(retained) => {
                    if retained != reported {
                        report(retained);
                    }
                    reported = retained;
                }
                Err(error) if waited_out(log, "retention", &error) => {}
                Err(error) => return Err(error),
            }
            match reclaim_sqlite_space(store).await {
                Ok(_) => {}
                Err(error) if waited_out(log, "space_reclaim", &error) => {}
                Err(error) => return Err(error),
            }
            retained_at = Some(Instant::now());
        }
        match wal_checkpoint(store).await {
            Ok(()) => {}
            Err(error) if waited_out(log, "wal_checkpoint", &error) => {}
            Err(error) => return Err(error),
        }
        tokio::select! {
            _ = tokio::time::sleep(MAINTENANCE_INTERVAL) => {},
            result = shutdown.changed() => { if result.is_err() { break; } },
        }
    }
    Ok(())
}

/// Whether maintenance waits out `error` from `step` until its next pass, as `control_outage` decides; a step stopped at the control database's statement limit says so in the log.
fn waited_out(log: fn(&str), step: &str, error: &ControlError) -> bool {
    if let ControlError::WriterBudgetExceeded(_) = error {
        log(&format!("writer_budget_retry work=maintenance/{step}"));
    }
    if error.timed_out() {
        log_statement_timeout(
            &format!("maintenance/{step}"),
            MAINTENANCE_INTERVAL,
            (Duration::ZERO, 1),
        );
    }
    control_outage(error)
}
