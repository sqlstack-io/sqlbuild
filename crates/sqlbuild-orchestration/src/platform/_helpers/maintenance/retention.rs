//! Every retention policy runs in one bounded pass; each part is safe to repeat.

use std::collections::BTreeSet;
use std::future::Future;
use std::sync::{Arc, Mutex};

use chrono::TimeDelta;
use dagnet_server::platform::constants::LOCATION_RETENTION_DAYS;
use dagnet_server::platform::main::maintenance::drain::drain;
use dagnet_server::platform::main::maintenance::prune_location_history::prune_location_history;
use sqlbuild_recall::schema::constants::INVOCATION_TABLES;
use sqlbuild_recall::schema::main::table_spec::table_spec;

use crate::platform::_helpers::maintenance::lost_runs::record_lost_runs;
use crate::platform::constants::{HEARTBEAT_RETENTION_DAYS, PLATFORM_ALERT_RETENTION_DAYS};
use crate::platform::models::{ExpiredClaim, RetentionPolicies};
use crate::runs::constants::{RUN_LOG_DIGEST_CHUNK, RUN_LOG_RETENTION_BATCH};
use crate::runs::models::RunLogRetention;
use crate::snapshots::main::publication::prune_snapshots::prune_snapshots;
use crate::warehouse_metadata::constants::MAX_HISTORY_RECORDS;
use crate::warehouse_metadata::main::ingest::prune_state_history::prune_state_history;
use crate::warehouse_metadata::main::ingest::prune_statistics::prune_statistics;
use dagnet_auth::credentials::main::audit::prune_audit::prune_audit;
use dagnet_server::run_output::main::prune_run_output::prune_run_output;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::decode_row::decode_row;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, ControlTransaction, Parameter, TransactionMode};
use dagnet_store::store_notes::main::within_store_request::within_store_request;
use dagnet_store::store_notes::models::StoreRequest;

/// A page of expired heartbeats, oldest first, read through an index on their time.
const PLATFORM_HEARTBEATS: &str = "SELECT storage_id FROM recall_events \
    WHERE event_type='platform_heartbeat' AND producer='platform' AND occurred_at<$1 \
    ORDER BY occurred_at LIMIT $2";

/// A page of platform events past the alert horizon, oldest first, read through the platform events index.
const PLATFORM_EVENTS: &str = "SELECT storage_id FROM recall_events \
    WHERE producer='platform' AND occurred_at<$1 ORDER BY occurred_at LIMIT $2";

/// The platform event deletions in the order they run, each with the name its writer turns carry, the table, key and page of events it deletes, and the days it keeps. Heartbeats only prove a replica was alive, so they go sooner than alerts; they go first, so the alert pass reads only rows it deletes.
pub(crate) const PLATFORM_RETENTION: [(&str, [&str; 3], i64); 2] = [
    (
        "pruning platform heartbeats",
        ["recall_events", "storage_id", PLATFORM_HEARTBEATS],
        HEARTBEAT_RETENTION_DAYS,
    ),
    (
        "pruning platform events",
        ["recall_events", "storage_id", PLATFORM_EVENTS],
        PLATFORM_ALERT_RETENTION_DAYS,
    ),
];

/// A page of recorded server requests past their horizon, oldest first, read through the request time index; no invocation owns them.
const SERVER_REQUEST_PAGE: &str = "SELECT request_id FROM recall_server_requests \
    WHERE requested_at<$1 ORDER BY requested_at LIMIT $2";

/// Recorded server requests go by age alone, with the name their writer turns carry and the table, key and page they delete by.
pub(crate) const SERVER_REQUESTS: (&str, [&str; 3]) = (
    "pruning server requests",
    ["recall_server_requests", "request_id", SERVER_REQUEST_PAGE],
);

/// A page of expired plans that still have diffs, oldest first, read through the work expiry index.
const PLAN_DIFF_PAGE: &str = "SELECT w.request_id FROM sqb_location_work w WHERE w.expires_at<$1 \
    AND EXISTS (SELECT 1 FROM sqb_plan_diffs d WHERE d.request_id=w.request_id) \
    ORDER BY w.expires_at LIMIT $2";

/// The diffs of expired plans go before their work, a page of plans at a time, with the name their writer turns carry and the table, key and page they delete by.
pub(crate) const PLAN_DIFFS: (&str, [&str; 3]) = (
    "pruning plan diffs",
    ["sqb_plan_diffs", "request_id", PLAN_DIFF_PAGE],
);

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
    named("pruning run logs", prune_run_logs(store, run_logs)).await?;
    if let Some((output, days)) = &run_output {
        named("pruning run output", async {
            while prune_run_output(store, output, *days).await > 0 {
                tokio::task::yield_now().await;
            }
        })
        .await;
    }
    named("pruning snapshots", prune_snapshots(store, snapshots)).await?;
    named("pruning warehouse statistics", async {
        while prune_statistics(store, statistics).await? == MAX_HISTORY_RECORDS {
            tokio::task::yield_now().await;
        }
        Ok::<_, ControlError>(())
    })
    .await?;
    named("pruning state history", async {
        while prune_state_history(store, state_history).await?.1 {
            tokio::task::yield_now().await;
        }
        Ok::<_, ControlError>(())
    })
    .await?;
    for (name, deletion, days) in PLATFORM_RETENTION {
        named(
            name,
            drain(store, &page_deletion(store, deletion), |now| {
                vec![Parameter::Time(now - TimeDelta::days(days))]
            }),
        )
        .await?;
    }
    let (name, deletion) = SERVER_REQUESTS;
    named(
        name,
        drain(store, &page_deletion(store, deletion), |now| {
            vec![Parameter::Time(server_requests.cutoff(now))]
        }),
    )
    .await?;
    let (name, deletion) = PLAN_DIFFS;
    named(
        name,
        drain(store, &page_deletion(store, deletion), |now| {
            vec![Parameter::Time(
                now - TimeDelta::days(LOCATION_RETENTION_DAYS),
            )]
        }),
    )
    .await?;
    named("pruning location history", prune_location_history(store)).await?;
    Ok(named(
        "pruning the security audit",
        prune_audit(store, audit, sinks),
    )
    .await?
    .1)
}

/// `step` with every writer turn it takes named `name`, so a writer hold over budget says which retention step held it.
async fn named<T>(name: &str, step: impl Future<Output = T>) -> T {
    let request = StoreRequest {
        route: Mutex::new(Some(name.to_owned())),
        ..StoreRequest::default()
    };
    within_store_request(Arc::new(request), step).await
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
        let transaction =
            record_lost_runs(transaction, &expired, now - retention.cutoff(now)).await?;
        let claims: Vec<String> = expired.into_iter().map(|expired| expired.claim).collect();
        let transaction = delete_logs(transaction, &claims).await?;
        commit(transaction).await?;
        deleted += claims.len();
        if claims.len() < RUN_LOG_RETENTION_BATCH {
            return Ok(deleted);
        }
    }
}

/// Delete the rows of `table` whose `key` the `page` of keys selects, returning each key. Without statistics PostgreSQL may read a page given as `IN` by hashing every row of the table; a page given as an array it plans as a few lookups on the key's index, however big the table.
pub(crate) fn page_deletion(store: &ControlStore, [table, key, page]: [&str; 3]) -> String {
    let keys = if matches!(store, ControlStore::Postgres(_)) {
        format!("= ANY(ARRAY({page}))")
    } else {
        format!("IN ({page})")
    };
    format!("DELETE FROM {table} WHERE {key} {keys} RETURNING {key}")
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
