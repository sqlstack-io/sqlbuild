//! One maintenance role per server: health alerts, WAL resets, retention and SQLite space reclamation.

use std::time::{Duration, Instant};

use tokio::sync::watch;

use crate::platform::_helpers::maintenance::retention::retain;
use crate::platform::_helpers::maintenance::watchdog::scan_health;
use crate::platform::constants::MAINTENANCE_INTERVAL;
use crate::platform::models::RetentionPolicies;
use crate::webhooks::models::{Webhook, WebhookSource};
use dagnet_server::health::main::reclaim_sqlite_space::reclaim_sqlite_space;
use dagnet_server::health::main::wal_checkpoint::wal_checkpoint;
use dagnet_server::health::models::ServerHealth;
use dagnet_store::causes::main::control_outage::control_outage;
use dagnet_store::causes::main::log_statement_timeout::log_statement_timeout;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// Only this server's security-audit sinks acknowledge; `report` hears each new retained count.
pub async fn run_maintenance(
    (store, server): (&ControlStore, &ServerHealth),
    (retention, sinks): (RetentionPolicies, &[Webhook]),
    (report, mut shutdown): (impl Fn(i64), watch::Receiver<bool>),
) -> Result<(), ControlError> {
    let sinks: Vec<String> = sinks
        .iter()
        .filter(|sink| matches!(sink.source, WebhookSource::SecurityAudit))
        .map(|sink| sink.sink_id.clone())
        .collect();
    let mut reported = 0;
    let mut retained_at: Option<Instant> = None;
    while !*shutdown.borrow() {
        match scan_health(store, (server, retention.run_logs), &shutdown).await {
            Ok(()) => {}
            Err(error) if waited_out("health_scan", &error) => {}
            Err(error) => return Err(error),
        }
        if retained_at.is_none_or(|at| at.elapsed() >= Duration::from_secs(60)) {
            match retain(store, retention.clone(), &sinks).await {
                Ok(retained) => {
                    if retained != reported {
                        report(retained);
                    }
                    reported = retained;
                }
                Err(error) if waited_out("retention", &error) => {}
                Err(error) => return Err(error),
            }
            match reclaim_sqlite_space(store).await {
                Ok(_) => {}
                Err(error) if waited_out("space_reclaim", &error) => {}
                Err(error) => return Err(error),
            }
            retained_at = Some(Instant::now());
        }
        match wal_checkpoint(store).await {
            Ok(()) => {}
            Err(error) if waited_out("wal_checkpoint", &error) => {}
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
fn waited_out(step: &str, error: &ControlError) -> bool {
    if let ControlError::WriterBudgetExceeded(_) = error {
        crate::health::main::log_server_line::log_server_line(&format!(
            "writer_budget_retry work=maintenance/{step}"
        ));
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
