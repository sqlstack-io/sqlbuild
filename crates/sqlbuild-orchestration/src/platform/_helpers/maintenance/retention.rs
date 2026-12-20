//! Every retention policy runs in one bounded pass; each part is safe to repeat.

use std::collections::BTreeSet;
use std::time::Duration;

use chrono::{DateTime, TimeDelta, Utc};
use rusqlite::config::DbConfig;
use sqlbuild_recall::schema::constants::INVOCATION_TABLES;
use sqlbuild_recall::schema::main::table_spec::table_spec;

use crate::platform::_helpers::maintenance::lost_runs::record_lost_runs;
use crate::platform::constants::{
    CHECKPOINT_READER_WAIT_MS, HEARTBEAT_PAGE, HEARTBEAT_RETENTION_DAYS, LOCATION_RETENTION_DAYS,
    PLATFORM_ALERT_RETENTION_DAYS, SENSOR_EVALUATION_RETENTION_DAYS,
};
use crate::platform::models::{ExpiredClaim, RetentionPolicies};
use crate::run_output::main::prune_run_output::prune_run_output;
use crate::runs::constants::{RUN_LOG_DIGEST_CHUNK, RUN_LOG_RETENTION_BATCH};
use crate::runs::models::RunLogRetention;
use crate::snapshots::main::publication::prune_snapshots::prune_snapshots;
use crate::warehouse_metadata::constants::{
    MAX_HISTORY_RECORDS, SQLITE_AUTO_VACUUM_INCREMENTAL, SQLITE_RECLAIM_FREE_SHARE,
    SQLITE_RECLAIM_MIN_FREE_PAGES, SQLITE_RECLAIM_STEP_PAGES,
};
use crate::warehouse_metadata::main::ingest::prune_state_history::prune_state_history;
use crate::warehouse_metadata::main::ingest::prune_statistics::prune_statistics;
use dagnet_auth::credentials::main::audit::prune_audit::prune_audit;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::decode_row::decode_row;
use dagnet_store::store::main::query::query;
use dagnet_store::store::main::write::write;
use dagnet_store::store::models::{ControlStore, ControlTransaction, Parameter, TransactionMode};

/// Old evaluation phases go once a later attempt of the same sensor exists.
const SENSOR_EVALUATIONS: &str = "DELETE FROM sqb_sensor_evaluation_events WHERE event_id IN (SELECT e.event_id \
    FROM sqb_sensor_evaluation_events e WHERE e.occurred_at<$1 AND EXISTS (SELECT 1 \
    FROM sqb_sensor_evaluation_events later WHERE later.trigger_id=e.trigger_id \
    AND later.phase='requested' AND later.occurred_at>e.occurred_at) \
    ORDER BY e.occurred_at LIMIT $2) RETURNING event_id";

/// Heartbeats only prove a replica was alive, so they go sooner than alerts.
const PLATFORM_EVENTS: &str = "DELETE FROM recall_events WHERE storage_id IN (SELECT storage_id FROM recall_events \
    WHERE producer='platform' AND occurred_at<CASE WHEN event_type='platform_heartbeat' \
    THEN $1 ELSE $2 END ORDER BY storage_id LIMIT $3) RETURNING storage_id";

/// Recorded server requests go by age alone; no invocation owns them.
const SERVER_REQUESTS: &str = "DELETE FROM recall_server_requests WHERE request_id IN (SELECT request_id \
    FROM recall_server_requests WHERE requested_at<$1 ORDER BY requested_at LIMIT $2) RETURNING request_id";

/// The diffs of expired plans go before their work, a page of plans at a time.
const PLAN_DIFFS: &str = "DELETE FROM sqb_plan_diffs WHERE request_id IN (SELECT w.request_id \
    FROM sqb_location_work w WHERE w.expires_at<$1 AND EXISTS (SELECT 1 FROM sqb_plan_diffs d \
    WHERE d.request_id=w.request_id) ORDER BY w.expires_at LIMIT $2) RETURNING request_id";
/// Expired location work goes first, then instances that no remaining work names.
const LOCATION_WORK: &str = "DELETE FROM sqb_location_work WHERE request_id IN (SELECT request_id \
    FROM sqb_location_work WHERE expires_at<$1 ORDER BY expires_at LIMIT $2) RETURNING request_id";
const LOCATION_INSTANCES: &str = "DELETE FROM sqb_location_instances WHERE last_seen_at<$1 AND instance_id IN (SELECT i.instance_id \
    FROM sqb_location_instances i WHERE i.last_seen_at<$1 AND NOT EXISTS (SELECT 1 \
    FROM sqb_location_work w WHERE w.session_id=i.instance_id) \
    ORDER BY i.last_seen_at LIMIT $2) RETURNING instance_id";

/// Claims of finished runs past either limit whose worker log is still stored, oldest first, each with its run and whether its target copies Recall to a store of its own. A target whose location reported copying Recall to its own store within the age limit keeps its runs by age alone, so a store that is down while many runs finish still receives them. Worker invocations are `worker/<claim>` and `worker/<claim>/<session>`; the stored logs, not every run ever finished, bound the read. A finished run no longer names its worker, so the scheduler's `run_claimed` event, whose ID is the claim, links the two. A run is past the count limit once it is no newer than its target's run just past it, read from the target's index, and each stored log's claim event is read by its key, so a pass costs the same however many runs finished before. `{claim_id}` and `{claimed_run_id}` are `logged.claim` and `claimed.run_id` as `claim_keys` gives them.
const EXPIRED_CLAIMS: &str = "WITH logged AS (\
    SELECT DISTINCT substr(invocation_id, 8, 36) AS claim FROM recall_invocations \
    WHERE invocation_id > 'worker/' AND invocation_id < 'worker0' \
    AND (length(invocation_id) = 43 OR substr(invocation_id, 44, 1) = '/') \
    UNION SELECT DISTINCT substr(invocation_id, 8, 36) AS claim FROM recall_output \
    WHERE invocation_id > 'worker/' AND invocation_id < 'worker0' \
    AND (length(invocation_id) = 43 OR substr(invocation_id, 44, 1) = '/')), \
    claimed AS MATERIALIZED (SELECT logged.claim, (SELECT e.run_id FROM recall_events e WHERE e.event_id = {claim_id} \
    AND e.event_type = 'run_claimed' AND e.producer = 'scheduler') AS run_id FROM logged), \
    finished AS MATERIALIZED (SELECT claimed.claim, r.run_id, r.location_id, r.target, r.job_key, r.ended_at \
    FROM claimed CROSS JOIN sqb_runs r \
    WHERE r.run_id = {claimed_run_id} AND r.ended_at IS NOT NULL AND r.status IN ('success', 'warn', 'failed', 'cancelled', 'skipped', 'blocked')), \
    bounds AS MATERIALIZED (SELECT t.location_id, t.target, \
    (SELECT n.ended_at FROM sqb_runs n WHERE n.location_id = t.location_id AND n.target = t.target \
    AND n.ended_at IS NOT NULL AND n.status IN ('success', 'warn', 'failed', 'cancelled', 'skipped', 'blocked') \
    ORDER BY n.ended_at DESC, n.run_id DESC LIMIT 1 OFFSET $1) AS bound_at, \
    (SELECT n.run_id FROM sqb_runs n WHERE n.location_id = t.location_id AND n.target = t.target \
    AND n.ended_at IS NOT NULL AND n.status IN ('success', 'warn', 'failed', 'cancelled', 'skipped', 'blocked') \
    ORDER BY n.ended_at DESC, n.run_id DESC LIMIT 1 OFFSET $1) AS bound_id \
    FROM (SELECT DISTINCT location_id, target FROM finished) t), \
    delivering AS (SELECT DISTINCT payload->>'location_id' AS location_id, payload->'report'->>'target' AS target \
    FROM recall_events WHERE event_type = 'location_health' AND occurred_at >= $2 \
    AND payload->'report'->'health'->>'kind' = 'recall_delivery') \
    SELECT f.claim, CAST(f.run_id AS TEXT) AS run_id, CAST(f.location_id AS TEXT) AS location_id, f.target, f.job_key, f.ended_at, \
    CASE WHEN EXISTS (SELECT 1 FROM delivering WHERE delivering.location_id = CAST(f.location_id AS TEXT) \
    AND delivering.target = f.target) THEN 1 ELSE 0 END AS delivering \
    FROM finished f JOIN bounds b ON b.location_id = f.location_id AND b.target = f.target \
    WHERE ((f.ended_at < b.bound_at OR (f.ended_at = b.bound_at AND f.run_id <= b.bound_id)) \
    AND NOT EXISTS (SELECT 1 FROM delivering WHERE delivering.location_id = CAST(f.location_id AS TEXT) \
    AND delivering.target = f.target)) \
    OR f.ended_at < $2 ORDER BY f.ended_at LIMIT $3";

/// Returns how many audit rows outlive their horizon because a sink has not acknowledged them.
pub(crate) async fn retain(
    store: &ControlStore,
    RetentionPolicies {
        audit,
        statistics,
        snapshots,
        run_logs,
        state_history,
        server_requests,
        run_output,
    }: RetentionPolicies,
    sinks: &[String],
) -> Result<i64, ControlError> {
    prune_run_logs(store, run_logs).await?;
    if let Some((output, days)) = &run_output {
        while prune_run_output(store, output, *days).await > 0 {
            tokio::task::yield_now().await;
        }
    }
    prune_snapshots(store, snapshots).await?;
    while prune_statistics(store, statistics).await? == MAX_HISTORY_RECORDS {
        tokio::task::yield_now().await;
    }
    while prune_state_history(store, state_history).await?.1 {
        tokio::task::yield_now().await;
    }
    drain(store, PLATFORM_EVENTS, |now| {
        vec![
            Parameter::Time(now - TimeDelta::days(HEARTBEAT_RETENTION_DAYS)),
            Parameter::Time(now - TimeDelta::days(PLATFORM_ALERT_RETENTION_DAYS)),
        ]
    })
    .await?;
    drain(store, SERVER_REQUESTS, |now| {
        vec![Parameter::Time(server_requests.cutoff(now))]
    })
    .await?;
    for sql in [PLAN_DIFFS, LOCATION_WORK, LOCATION_INSTANCES] {
        drain(store, sql, |now| {
            vec![Parameter::Time(
                now - TimeDelta::days(LOCATION_RETENTION_DAYS),
            )]
        })
        .await?;
    }
    drain(store, SENSOR_EVALUATIONS, |now| {
        vec![Parameter::Time(
            now - TimeDelta::days(SENSOR_EVALUATION_RETENTION_DAYS),
        )]
    })
    .await?;
    Ok(prune_audit(store, audit, sinks).await?.1)
}

/// Deletes one page per writer transaction until a page comes back short, so the lock is never held long.
async fn drain(
    store: &ControlStore,
    sql: &str,
    cutoffs: impl Fn(DateTime<Utc>) -> Vec<Parameter>,
) -> Result<(), ControlError> {
    loop {
        let deleted = write(store, |transaction| async {
            let mut parameters = cutoffs(transaction.now);
            parameters.push(Parameter::Integer(HEARTBEAT_PAGE as i64));
            let (transaction, rows) = query(transaction, sql, parameters).await?;
            Ok((transaction, rows.len()))
        })
        .await?;
        if deleted < HEARTBEAT_PAGE {
            return Ok(());
        }
        tokio::task::yield_now().await;
    }
}

/// A finished run's worker log goes whole once it is too old or too many newer runs finished; the run, its nodes and the scheduler's node history stay. Batches commit independently; a repeated or interrupted pass finds only logs still stored.
pub(crate) async fn prune_run_logs(
    store: &ControlStore,
    retention: RunLogRetention,
) -> Result<usize, ControlError> {
    let mut deleted = 0;
    loop {
        let transaction = begin(store, TransactionMode::Write).await?;
        let now = transaction.now;
        let (claim_id, claimed_run_id) = claim_keys(transaction.is_postgres());
        let (transaction, rows) = query(
            transaction,
            &EXPIRED_CLAIMS
                .replace("{claim_id}", &claim_id)
                .replace("{claimed_run_id}", &claimed_run_id),
            vec![
                Parameter::Integer(i64::from(retention.count())),
                Parameter::Time(retention.cutoff(now)),
                Parameter::Integer(RUN_LOG_RETENTION_BATCH as i64),
            ],
        )
        .await?;
        let expired: Vec<ExpiredClaim> =
            rows.into_iter().map(decode_row).collect::<Result<_, _>>()?;
        let transaction = record_lost_runs(transaction, &expired).await?;
        let claims: Vec<String> = expired.into_iter().map(|expired| expired.claim).collect();
        let transaction = delete_logs(transaction, &claims).await?;
        commit(transaction).await?;
        deleted += claims.len();
        if claims.len() < RUN_LOG_RETENTION_BATCH {
            return Ok(deleted);
        }
    }
}

/// `logged.claim` and `claimed.run_id` as the keys they look up: on PostgreSQL, the claim in the default collation of `recall_events.event_id` rather than the byte order of `invocation_id`, and the run ID cast to a UUID, with text that isn't one matching nothing rather than failing the read.
fn claim_keys(postgres: bool) -> (String, String) {
    if postgres {
        (
            "logged.claim COLLATE \"default\"".into(),
            "CASE WHEN claimed.run_id ~ '^[0-9a-fA-F]{8}(-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}$' \
             THEN CAST(claimed.run_id AS UUID) END"
                .into(),
        )
    } else {
        ("logged.claim".into(), "claimed.run_id".into())
    }
}

/// Every Recall row of the claims' invocations, then stored artifacts no remaining reference names. `worker/<claim>/<session>` sorts between `worker/<claim>/` and `worker/<claim>0` in byte order, which SQLite uses and PostgreSQL control stores declare for `invocation_id`, so each range reads the index.
async fn delete_logs(
    mut transaction: ControlTransaction,
    claims: &[String],
) -> Result<ControlTransaction, ControlError> {
    let parameters: Vec<Parameter> = claims
        .iter()
        .flat_map(|claim| {
            let namespace = format!("worker/{claim}");
            [format!("{namespace}/"), format!("{namespace}0"), namespace]
        })
        .map(Parameter::Text)
        .collect();
    let ranges: Vec<String> = (0..claims.len())
        .map(|index| {
            let first = 3 * index + 1;
            format!(
                "invocation_id=${} OR (invocation_id>${first} AND invocation_id<${})",
                first + 2,
                first + 1
            )
        })
        .collect();
    if ranges.is_empty() {
        return Ok(transaction);
    }
    let owned = format!("({})", ranges.join(" OR "));
    let rows;
    (transaction, rows) = query(
        transaction,
        &format!("SELECT DISTINCT digest FROM recall_artifact_refs WHERE {owned}"),
        parameters.clone(),
    )
    .await?;
    let digests: BTreeSet<String> = rows
        .iter()
        .filter_map(|row| row["digest"].as_str().map(str::to_owned))
        .collect();
    for table in INVOCATION_TABLES {
        (transaction, _) = query(
            transaction,
            &format!("DELETE FROM {} WHERE {owned}", table_spec(table).name),
            parameters.clone(),
        )
        .await?;
    }
    let digests: Vec<String> = digests.into_iter().collect();
    for chunk in digests.chunks(RUN_LOG_DIGEST_CHUNK) {
        (transaction, _) = query(
            transaction,
            &format!(
                "DELETE FROM recall_artifacts WHERE digest IN ({}) AND NOT EXISTS \
                 (SELECT 1 FROM recall_artifact_refs AS ref WHERE ref.digest = recall_artifacts.digest)",
                Parameter::placeholders(1..=chunk.len())
            ),
            chunk.iter().cloned().map(Parameter::Text).collect(),
        )
        .await?;
    }
    Ok(transaction)
}

/// Copy the WAL into the database and truncate it, or leave it for the next pass if readers stay.
pub(crate) async fn wal_checkpoint(store: &ControlStore) -> Result<(), ControlError> {
    let ControlStore::Sqlite(path) = store else {
        return Ok(());
    };
    let path = path.clone();
    tokio::task::spawn_blocking(move || {
        let connection = rusqlite::Connection::open(&path)?;
        connection.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)?;
        connection.busy_timeout(Duration::from_millis(CHECKPOINT_READER_WAIT_MS))?;
        connection.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
        Ok(())
    })
    .await?
}

/// Return a SQLite store's free pages to the disk after pruning; returns whether pages were freed.
pub(crate) async fn reclaim_sqlite_space(store: &ControlStore) -> Result<bool, ControlError> {
    let ControlStore::Sqlite(path) = store else {
        return Ok(false);
    };
    let path = path.clone();
    tokio::task::spawn_blocking(move || {
        let connection = rusqlite::Connection::open(&path)?;
        connection.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)?;
        connection.busy_timeout(Duration::from_millis(CHECKPOINT_READER_WAIT_MS))?;
        let pragma = |name: &str| -> rusqlite::Result<i64> {
            connection.query_row(&format!("PRAGMA {name}"), [], |row| row.get(0))
        };
        let free = pragma("freelist_count")?;
        if free == 0 {
            return Ok(false);
        }
        if pragma("auto_vacuum")? == SQLITE_AUTO_VACUUM_INCREMENTAL {
            let mut vacuum = connection.prepare(&format!(
                "PRAGMA incremental_vacuum({SQLITE_RECLAIM_STEP_PAGES})"
            ))?;
            let mut steps = vacuum.raw_query();
            while steps.next()?.is_some() {}
            return Ok(true);
        }
        let pages = pragma("page_count")?;
        if free < SQLITE_RECLAIM_MIN_FREE_PAGES
            || (free as f64) < (pages as f64) * SQLITE_RECLAIM_FREE_SHARE
        {
            return Ok(false);
        }
        connection.execute_batch("PRAGMA auto_vacuum=INCREMENTAL; VACUUM")?;
        Ok(true)
    })
    .await?
}
