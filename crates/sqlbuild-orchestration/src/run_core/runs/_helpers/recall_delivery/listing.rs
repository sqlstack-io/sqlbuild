//! Finished runs of a location target, the worker invocations stored under their claims, and the scheduler's decisions about them.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::run_core::runs::_helpers::recall_delivery::windows::EndedRange;
use crate::run_core::runs::constants::{
    RECALL_DELIVERY_CLAIMS_PER_STATEMENT, SCHEDULER_INVOCATION_PREFIX,
};
use crate::run_core::runs::main::recall_delivery::delivered_scheduler_events::delivered_scheduler_events;
use crate::run_core::runs::models::{
    RecallDeliveryInvocation, RecallDeliveryRunCursor, RecallDeliveryWindow,
};
use crate::run_core::runs::types::RunHost;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use dagnet_store::store::types::Row;

/// The transaction with PostgreSQL's JIT compilation off until it ends: the listing's statements are short index walks whose estimated cost passes the JIT threshold, and compiling them takes ten times as long as running them.
pub(crate) async fn without_jit(
    transaction: ControlTransaction,
) -> Result<ControlTransaction, ControlError> {
    let true = transaction.is_postgres() else {
        return Ok(transaction);
    };
    let (transaction, _) = query(transaction, "SET LOCAL jit = off", vec![]).await?;
    Ok(transaction)
}

/// Runs of the location target in `ranges` after `window`'s cursor, oldest first, ties by run ID: at most one more than its limit, so the caller can tell whether another page follows. Each range is read on its own, so the runs between them are never walked.
pub(crate) async fn ended_runs(
    mut transaction: ControlTransaction,
    scope: (Uuid, &str),
    (ranges, window): (&[EndedRange], &RecallDeliveryWindow),
) -> Result<(ControlTransaction, Vec<(Uuid, DateTime<Utc>)>), ControlError> {
    let wanted: Option<usize> = window.limit.map(|limit| limit + 1);
    let mut ended: Vec<(Uuid, DateTime<Utc>)> = Vec::new();
    for range in ranges.iter().filter(|range| after_cursor(range, window)) {
        let remaining: Option<usize> = wanted.map(|wanted| wanted - ended.len());
        if remaining == Some(0) {
            break;
        }
        let runs;
        (transaction, runs) =
            ended_in(transaction, scope, (*range, window.after), remaining).await?;
        ended.extend(runs);
    }
    Ok((transaction, ended))
}

/// Whether any of `range` lies after the window's cursor.
fn after_cursor((_, end): &EndedRange, window: &RecallDeliveryWindow) -> bool {
    end.zip(window.after)
        .is_none_or(|(end, after)| end > after.ended_at)
}

/// Runs of the location target that ended in `range` after `after`, oldest first, at most `limit`.
async fn ended_in(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
    ((start, end), after): (EndedRange, Option<RecallDeliveryRunCursor>),
    limit: Option<usize>,
) -> Result<(ControlTransaction, Vec<(Uuid, DateTime<Utc>)>), ControlError> {
    let mut sql: String = String::from(
        "SELECT run_id, ended_at FROM {prefix}runs WHERE location_id=$1 AND target=$2 \
         AND ended_at IS NOT NULL AND ended_at>=$3",
    );
    let mut parameters: Vec<Parameter> = vec![
        Parameter::Id(location_id),
        Parameter::Text(target.to_owned()),
        Parameter::Time(start),
    ];
    if let Some(end) = end {
        parameters.push(Parameter::Time(end));
        sql.push_str(&format!(" AND ended_at<${}", parameters.len()));
    }
    if let Some(after) = after {
        parameters.extend([Parameter::Time(after.ended_at), Parameter::Id(after.run_id)]);
        let (ended, run) = (parameters.len() - 1, parameters.len());
        sql.push_str(&format!(
            " AND (ended_at>${ended} OR (ended_at=${ended} AND run_id>${run}))"
        ));
    }
    sql.push_str(" ORDER BY ended_at, run_id");
    if let Some(limit) = limit {
        sql.push_str(&format!(" LIMIT {limit}"));
    }
    let (transaction, runs) = query(transaction, &sql, parameters).await?;
    let ended = runs
        .iter()
        .map(ended_run)
        .collect::<Result<Vec<_>, ControlError>>()?;
    Ok((transaction, ended))
}

/// One stored run's ID and end.
fn ended_run(run: &Row) -> Result<(Uuid, DateTime<Utc>), ControlError> {
    let run_id = Uuid::parse_str(run["run_id"].as_str().unwrap_or_default())
        .map_err(|error| ControlError::Schema(format!("stored run ID: {error}")))?;
    let ended_at = DateTime::parse_from_rfc3339(run["ended_at"].as_str().unwrap_or_default())
        .map_err(|error| ControlError::Schema(format!("stored run end: {error}")))?
        .to_utc();
    Ok((run_id, ended_at))
}

/// Each run's `worker/<claim>` namespaces, with the run and when it ended, in run order.
pub(crate) fn worker_claims(
    ended: &[(Uuid, DateTime<Utc>)],
    namespaces: &BTreeMap<Uuid, Vec<String>>,
) -> Vec<(String, Uuid, DateTime<Utc>)> {
    let mut workers: Vec<(String, Uuid, DateTime<Utc>)> = Vec::new();
    for (run_id, ended_at) in ended {
        for namespace in namespaces.get(run_id).into_iter().flatten() {
            if namespace.starts_with("worker/") {
                workers.push((namespace.clone(), *run_id, *ended_at));
            }
        }
    }
    workers
}

/// Each run's `scheduler/<run>` invocation that recorded a decision its location delivers, a bounded number of runs per statement; one decision row each, through the delivered decisions' index, however many events the run recorded.
pub(crate) async fn scheduler_decisions(
    mut transaction: ControlTransaction,
    ended: &[(Uuid, DateTime<Utc>)],
) -> Result<(ControlTransaction, Vec<RecallDeliveryInvocation>), ControlError> {
    let sql: String = decisions_query(transaction.is_postgres());
    let mut deliveries: Vec<RecallDeliveryInvocation> = Vec::new();
    for chunk in ended.chunks(RECALL_DELIVERY_CLAIMS_PER_STATEMENT) {
        let schedulers: Vec<(String, Uuid, DateTime<Utc>)> = chunk
            .iter()
            .map(|(run_id, ended_at)| {
                (
                    format!("{SCHEDULER_INVOCATION_PREFIX}{run_id}"),
                    *run_id,
                    *ended_at,
                )
            })
            .collect();
        let rows;
        (transaction, rows) = query(transaction, &sql, vec![invocation_list(&schedulers)]).await?;
        deliveries.extend(owned_invocations(&rows, &schedulers));
    }
    Ok((transaction, deliveries))
}

/// Each listed scheduler invocation's start, read from one of its delivered decisions, when it recorded one.
fn decisions_query(postgres: bool) -> String {
    format!(
        "SELECT invocation_id, invocation_started_at FROM (SELECT ids.value AS invocation_id, \
         (SELECT invocation_started_at FROM recall_events WHERE recall_events.invocation_id=ids.value \
         AND event_type IN ({}) LIMIT 1) AS invocation_started_at FROM {} ids) decided \
         WHERE invocation_started_at IS NOT NULL",
        delivered_scheduler_events(),
        listed_values(postgres)
    )
}

/// The invocations stored under the claims, a bounded number of claims per statement.
pub(crate) async fn claimed_invocations<H: RunHost>(
    mut transaction: ControlTransaction,
    workers: &[(String, Uuid, DateTime<Utc>)],
) -> Result<(ControlTransaction, Vec<RecallDeliveryInvocation>), ControlError> {
    let sql: String = claims_query::<H>(transaction.is_postgres());
    let mut deliveries: Vec<RecallDeliveryInvocation> = Vec::new();
    for chunk in workers.chunks(RECALL_DELIVERY_CLAIMS_PER_STATEMENT) {
        let rows;
        (transaction, rows) = query(transaction, &sql, vec![invocation_list(chunk)]).await?;
        deliveries.extend(owned_invocations(&rows, chunk));
    }
    Ok((transaction, deliveries))
}

/// Each invocation once, with its start, stored under any listed claim namespace: the namespace itself and `worker/<claim>/<session>`. Each table's `invocation_id` index is walked from one invocation to the next and each invocation's start read from one of its rows, so the statement reads a few index entries per invocation, never every row; an invocation counts when any of its rows remains.
fn claims_query<H: RunHost>(postgres: bool) -> String {
    let tables: Vec<&'static str> = H::invocation_tables();
    let walks: Vec<String> = tables
        .iter()
        .enumerate()
        .map(|(index, table)| {
            format!(
                "walk_{index}(namespace, low, high, invocation_id) AS (\
                 SELECT namespace, low, high, (SELECT invocation_id FROM {table} \
                 WHERE invocation_id>=claims.namespace AND invocation_id<claims.high ORDER BY invocation_id LIMIT 1) FROM claims \
                 UNION ALL SELECT namespace, low, high, (SELECT invocation_id FROM {table} \
                 WHERE invocation_id>walk_{index}.invocation_id AND invocation_id<walk_{index}.high ORDER BY invocation_id LIMIT 1) \
                 FROM walk_{index} WHERE invocation_id IS NOT NULL)"
            )
        })
        .collect();
    let starts: Vec<String> = tables
        .iter()
        .enumerate()
        .map(|(index, table)| {
            format!(
                "SELECT invocation_id, (SELECT invocation_started_at FROM {table} \
                 WHERE {table}.invocation_id=walk_{index}.invocation_id LIMIT 1) AS invocation_started_at \
                 FROM walk_{index} WHERE invocation_id=namespace OR invocation_id>low"
            )
        })
        .collect();
    format!(
        "WITH RECURSIVE claims(namespace, low, high) AS (SELECT value, value || '/', value || '0' FROM {}), {} \
         SELECT invocation_id, MIN(invocation_started_at) AS invocation_started_at \
         FROM ({}) stored GROUP BY invocation_id ORDER BY invocation_id",
        listed_values(postgres),
        walks.join(", "),
        starts.join(" UNION ALL ")
    )
}

/// The rows of the JSON list parameter, each in a `value` column.
fn listed_values(postgres: bool) -> &'static str {
    if postgres {
        "jsonb_array_elements_text(CAST($1 AS JSONB))"
    } else {
        "json_each($1)"
    }
}

/// The listed invocation IDs or claim namespaces as the JSON list parameter.
fn invocation_list(invocations: &[(String, Uuid, DateTime<Utc>)]) -> Parameter {
    Parameter::Json(serde_json::Value::from(
        invocations
            .iter()
            .map(|(invocation_id, _, _)| invocation_id.clone())
            .collect::<Vec<String>>(),
    ))
}

/// The found invocations with the run whose claim names them.
fn owned_invocations(
    rows: &[Row],
    workers: &[(String, Uuid, DateTime<Utc>)],
) -> Vec<RecallDeliveryInvocation> {
    let owners: BTreeMap<&str, (Uuid, DateTime<Utc>)> = workers
        .iter()
        .map(|(namespace, run_id, ended_at)| (namespace.as_str(), (*run_id, *ended_at)))
        .collect();
    let mut found: Vec<RecallDeliveryInvocation> = Vec::with_capacity(rows.len());
    for row in rows {
        let invocation_id: String = row["invocation_id"].as_str().unwrap_or_default().to_owned();
        let namespace: &str = invocation_id
            .match_indices('/')
            .nth(1)
            .map_or(invocation_id.as_str(), |(index, _)| &invocation_id[..index]);
        let Some((run_id, run_ended_at)) = owners.get(namespace).copied() else {
            continue;
        };
        found.push(RecallDeliveryInvocation {
            invocation_started_at: row["invocation_started_at"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
            invocation_id,
            run_id,
            run_ended_at,
        });
    }
    found
}
