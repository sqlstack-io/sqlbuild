//! Health scanning releases the writer lock between location, stalled work and trigger pages.

use chrono::TimeDelta;
use tokio::sync::watch;
use uuid::Uuid;

use crate::health::models::ServerHealth;
use crate::platform::_helpers::health::observations::{observe, observe_episode};
use crate::platform::_helpers::health::problems::calendar_low;
use crate::platform::_helpers::health::recall_backlogs::recall_backlogs;
use crate::platform::_helpers::location::liveness::{
    observe_failing_locations, scan_location_page,
};
use crate::platform::constants::{RECALL_DELIVERY_REPLY_SECONDS, STALLED_WORK_PAGE};
use crate::platform::main::work::fail_stalled_work::fail_stalled_work;
use crate::platform::models::{InstallationHealth, LocationFact, PlatformEvent, WatchdogTrigger};
use crate::runs::models::RunLogRetention;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::decode_row::decode_row;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{
    Connection, ControlStore, ControlTransaction, Parameter, TransactionMode,
};

/// A prune warning for the target recorded after its oldest waiting run ended, with time to spare for a pass's reply. A delivery report vouches only for runs that ended `RECALL_DELIVERY_REPLY_SECONDS` before it, so while such a warning stands no pass has emptied the backlog it warned about. Only warnings are read, through the events type index.
const OUTAGE_WARNED: &str = "SELECT 1 AS present FROM recall_events WHERE event_type='platform_recall_prune_soon' \
    AND occurred_at>$3 AND payload->'platform'->>'location_id'=$1 AND payload->'platform'->>'target'=$2 LIMIT 1";

pub(crate) async fn scan_health(
    store: &ControlStore,
    (server, retention): (&ServerHealth, RunLogRetention),
    shutdown: &watch::Receiver<bool>,
) -> Result<(), ControlError> {
    let transaction = begin(store, TransactionMode::Write).await?;
    let now = transaction.now;
    let (transaction, rows) = query(transaction,
        "SELECT i.installation_id, l.expires_at AS lease_expires_at, CASE WHEN l.expires_at>$1 THEN 1 ELSE 0 END AS leader \
         FROM sqb_installation i LEFT JOIN sqb_scheduler_lease l ON l.name='scheduler' WHERE i.singleton=1",
        vec![Parameter::Time(now)]).await?;
    let health: InstallationHealth = decode_row(
        rows.into_iter()
            .next()
            .ok_or_else(|| ControlError::Invalid("control store has no installation".into()))?,
    )?;
    let mut transaction = transaction;
    if health.leader == 0 {
        transaction = observe(
            transaction,
            health.installation_id,
            (PlatformEvent::SchedulerNoLeader, health.lease_expires_at),
        )
        .await?;
    }
    commit(transaction).await?;
    let mut location_after = None;
    while !*shutdown.borrow() {
        location_after = scan_location_page(store, health.installation_id, location_after).await?;
        if location_after.is_none() {
            break;
        }
        tokio::task::yield_now().await;
    }
    if !*shutdown.borrow() {
        observe_failing_locations(store, health.installation_id).await?;
    }
    while !*shutdown.borrow() {
        let (transaction, failed) =
            fail_stalled_work(begin(store, TransactionMode::Write).await?, None).await?;
        commit(transaction).await?;
        if i64::try_from(failed).unwrap_or(i64::MAX) < STALLED_WORK_PAGE {
            break;
        }
        tokio::task::yield_now().await;
    }
    let mut after = None;
    while !*shutdown.borrow() {
        after = scan_trigger_page(store, health.installation_id, after).await?;
        if after.is_none() {
            break;
        }
        tokio::task::yield_now().await;
    }
    if *shutdown.borrow() {
        return Ok(());
    }
    let transaction = begin(store, TransactionMode::Write).await?;
    let transaction = observe_prunes_soon(transaction, health.installation_id, retention).await?;
    commit(heartbeat(transaction, health.installation_id, server).await?).await?;
    Ok(())
}

/// Records `server`'s check-in for this 30-second window: its ID, role, version and the store's size.
pub(crate) async fn heartbeat(
    transaction: ControlTransaction,
    installation_id: Uuid,
    server: &ServerHealth,
) -> Result<ControlTransaction, ControlError> {
    let scheduler = server.state().scheduler.is_some();
    let (transaction, store_bytes) = store_bytes(transaction).await?;
    observe(
        transaction,
        installation_id,
        (
            PlatformEvent::Heartbeat {
                replica_id: server.server_id,
                store_bytes,
                scheduler: Some(scheduler),
                version: Some(server.version.clone()),
            },
            None,
        ),
    )
    .await
}

/// Each target whose oldest run waiting for its Recall store is halfway to deletion, once per outage, so platform sinks hear of it before runs are lost. Runs that were already waiting when it warned never warn again, however pruning or a slow recovery moves the oldest; runs that end later warn once they reach halfway themselves.
async fn observe_prunes_soon(
    transaction: ControlTransaction,
    installation_id: Uuid,
    retention: RunLogRetention,
) -> Result<ControlTransaction, ControlError> {
    let (mut transaction, backlogs) = recall_backlogs(transaction, retention).await?;
    for backlog in backlogs {
        let (LocationFact::RecallPruneSoon, Some(oldest_missing_at), Some(prunes_at)) =
            (backlog.fact, backlog.oldest_missing_at, backlog.prunes_at)
        else {
            continue;
        };
        let (next, warned) = query(
            transaction,
            OUTAGE_WARNED,
            vec![
                Parameter::Text(backlog.location_id.to_string()),
                Parameter::Text(backlog.target.clone()),
                Parameter::Time(
                    oldest_missing_at
                        + TimeDelta::seconds(i64::from(RECALL_DELIVERY_REPLY_SECONDS)),
                ),
            ],
        )
        .await?;
        transaction = next;
        if !warned.is_empty() {
            continue;
        }
        let episode = (
            backlog.location_id,
            backlog.target.clone(),
            oldest_missing_at,
        );
        let soon = PlatformEvent::RecallPruneSoon {
            location_id: backlog.location_id,
            target: backlog.target,
            missing: backlog.missing,
            oldest_missing_at,
            prunes_at,
        };
        transaction =
            observe_episode(transaction, installation_id, (soon, Some(episode), None)).await?;
    }
    Ok(transaction)
}

async fn scan_trigger_page(
    store: &ControlStore,
    installation_id: Uuid,
    after: Option<Uuid>,
) -> Result<Option<Uuid>, ControlError> {
    let cursor = after.map_or("", |_| "AND t.trigger_id>$1");
    let transaction = begin(store, TransactionMode::Write).await?;
    let now = transaction.now;
    let (mut transaction, rows) = query(
        transaction,
        &format!(
            "SELECT t.trigger_id, t.definition_json, s.next_due_at \
         FROM sqb_triggers t JOIN sqb_trigger_state s ON s.trigger_id=t.trigger_id \
         JOIN sqb_locations l ON l.location_id=t.location_id \
         WHERE t.kind='schedule' AND s.status='running' AND t.removed_in_snapshot_id IS NULL AND l.archived_at IS NULL \
         {cursor} ORDER BY t.trigger_id LIMIT 100"
        ),
        after.into_iter().map(Parameter::Id).collect(),
    )
    .await?;
    let triggers: Vec<WatchdogTrigger> =
        rows.into_iter().map(decode_row).collect::<Result<_, _>>()?;
    let next = triggers.last().map(|trigger| trigger.trigger_id);
    for trigger in triggers {
        if let Some(scheduled_for) = trigger.next_due_at
            && scheduled_for < now - TimeDelta::seconds(30)
        {
            transaction = observe(
                transaction,
                installation_id,
                (
                    PlatformEvent::TickOverdue {
                        trigger_id: trigger.trigger_id,
                        scheduled_for,
                    },
                    None,
                ),
            )
            .await?;
        }
        if let Some((refresh_at, horizon_end)) =
            calendar_low(&trigger.definition_json.schedule, now)
        {
            transaction = observe(
                transaction,
                installation_id,
                (
                    PlatformEvent::CalendarHorizonLow {
                        trigger_id: trigger.trigger_id,
                        refresh_at,
                        horizon_end,
                    },
                    None,
                ),
            )
            .await?;
        }
    }
    commit(transaction).await?;
    Ok(next)
}

/// SQLite's main file without its write-ahead log, or the whole PostgreSQL database.
pub(crate) async fn store_bytes(
    transaction: ControlTransaction,
) -> Result<(ControlTransaction, i64), ControlError> {
    let sql = if matches!(transaction.connection, Some(Connection::Postgres(_))) {
        "SELECT pg_database_size(current_database()) AS bytes"
    } else {
        "SELECT page_count * page_size AS bytes FROM pragma_page_count(), pragma_page_size()"
    };
    let (transaction, rows) = query(transaction, sql, Vec::new()).await?;
    let bytes = rows
        .first()
        .and_then(|row| row["bytes"].as_i64())
        .ok_or_else(|| ControlError::Invalid("control store size is unavailable".into()))?;
    Ok((transaction, bytes))
}
