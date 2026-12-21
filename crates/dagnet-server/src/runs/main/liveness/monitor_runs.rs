//! Observe heartbeat loss under the scheduler fence without releasing a live worker's claims.

use chrono::TimeDelta;
use uuid::Uuid;

use crate::runs::constants::{HEARTBEAT_TIMEOUT_SECONDS, MONITOR_BATCH_SIZE, STALE_RUNS_PER_TURN};
use dagnet_control::scheduler::main::check_lease::check_lease;
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{
    ControlStore, ControlTransaction, LeaseStep, Parameter, TransactionMode,
};

/// Mark up to `MONITOR_BATCH_SIZE` silent runs unresponsive, `STALE_RUNS_PER_TURN` to a writer turn; serialized writers make each turn's heartbeat inspection and the facts it records one atomic observation.
pub async fn monitor_runs(
    store: &ControlStore,
    lease: &SchedulerLease,
    mark: impl AsyncFn(
        ControlTransaction,
        dagnet_store::store::types::Row,
        (Uuid, Uuid),
        Option<&str>,
    ) -> Result<ControlTransaction, ControlError>,
) -> Result<usize, ControlError> {
    let mut observed = 0;
    while observed < MONITOR_BATCH_SIZE {
        let turn = STALE_RUNS_PER_TURN.min(MONITOR_BATCH_SIZE - observed);
        let (marked, more) = monitor_turn(store, lease, turn, &mark).await?;
        observed += marked;
        if !more {
            break;
        }
    }
    Ok(observed)
}

/// One writer turn marking up to `turn` silent runs; whether more were silent when it looked.
async fn monitor_turn(
    store: &ControlStore,
    lease: &SchedulerLease,
    turn: usize,
    mark: &impl AsyncFn(
        ControlTransaction,
        dagnet_store::store::types::Row,
        (Uuid, Uuid),
        Option<&str>,
    ) -> Result<ControlTransaction, ControlError>,
) -> Result<(usize, bool), ControlError> {
    let mut transaction = check_lease(
        begin(store, TransactionMode::Write).await?,
        lease,
        LeaseStep {
            name: "checking running runs for heartbeats",
            run_id: None,
        },
    )
    .await?;
    let cutoff = transaction.now - TimeDelta::seconds(HEARTBEAT_TIMEOUT_SECONDS);
    let lock = match store {
        ControlStore::Postgres(_) => " FOR UPDATE",
        ControlStore::Sqlite(_) => "",
    };
    let mut rows;
    (transaction, rows) = query(
        transaction,
        &format!(
            "SELECT r.run_id, r.status, r.cancel_requested_at, r.node_counts_json, \
         r.last_event_storage_id, r.worker_instance FROM {{prefix}}runs r \
         WHERE r.status='running' AND r.last_heartbeat_at<$1 \
         ORDER BY r.last_heartbeat_at, r.run_id LIMIT {}{lock}",
            turn + 1
        ),
        vec![Parameter::Time(cutoff)],
    )
    .await?;
    let more = rows.len() > turn;
    rows.truncate(turn);
    let marked = rows.len();
    for row in rows {
        let run_id: Uuid = serde_json::from_value(row["run_id"].clone())
            .map_err(|error| ControlError::Invalid(error.to_string()))?;
        let previous: i64 = serde_json::from_value(row["last_event_storage_id"].clone())
            .map_err(|error| ControlError::Invalid(error.to_string()))?;
        let event_id = Uuid::new_v5(&run_id, format!("unresponsive/{previous}").as_bytes());
        transaction = mark(
            transaction,
            row,
            (run_id, event_id),
            lease.origin.as_deref(),
        )
        .await?;
    }
    commit(
        check_lease(
            transaction,
            lease,
            LeaseStep {
                name: "checking running runs for heartbeats",
                run_id: None,
            },
        )
        .await?,
    )
    .await?;
    Ok((marked, more))
}
