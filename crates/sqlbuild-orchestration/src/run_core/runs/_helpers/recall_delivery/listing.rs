//! Finished runs of a location target, the worker invocations stored under their claims, and the scheduler's decisions about them.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::run_core::runs::constants::{
    DELIVERED_SCHEDULER_EVENTS, RECALL_DELIVERY_CLAIMS_PER_STATEMENT, SCHEDULER_INVOCATION_PREFIX,
};
use crate::run_core::runs::models::RecallDeliveryInvocation;
use crate::run_core::runs::types::RunHost;
use dagnet_server::evidence::main::runs_invocations::runs_invocations;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use dagnet_store::store::types::Row;

/// Runs that ended at or after `since`, oldest first, each run's scheduler decisions after its worker's invocations, so a pass that stops early never holds the decisions alone; each invocation once, with its earliest start. An invocation counts when any of its rows remains, so one whose worker never wrote its invocations row is listed too; a run's `scheduler/<run>` counts when it recorded a delivered decision.
pub(crate) async fn recall_deliveries_in<H: RunHost>(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
    since: DateTime<Utc>,
) -> Result<(ControlTransaction, Vec<RecallDeliveryInvocation>), ControlError> {
    let (transaction, ended) = ended_runs(transaction, (location_id, target), since).await?;
    let run_ids: Vec<Uuid> = ended.iter().map(|(run_id, _)| *run_id).collect();
    let (transaction, namespaces) = runs_invocations(transaction, &run_ids).await?;
    let (transaction, mut deliveries) =
        claimed_invocations::<H>(transaction, &worker_claims(&ended, &namespaces)).await?;
    let (transaction, decisions) = scheduler_decisions(transaction, &ended).await?;
    deliveries.extend(decisions);
    deliveries.sort_by_key(|delivery| {
        (
            delivery.run_ended_at,
            delivery
                .invocation_id
                .starts_with(SCHEDULER_INVOCATION_PREFIX),
            delivery.invocation_id.clone(),
        )
    });
    Ok((transaction, deliveries))
}

/// Runs of the location target that ended at or after `since`, oldest first.
async fn ended_runs(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
    since: DateTime<Utc>,
) -> Result<(ControlTransaction, Vec<(Uuid, DateTime<Utc>)>), ControlError> {
    let (transaction, runs) = query(
        transaction,
        "SELECT run_id, ended_at FROM {prefix}runs WHERE location_id=$1 AND target=$2 \
         AND ended_at IS NOT NULL AND ended_at>=$3 ORDER BY ended_at, run_id",
        vec![
            Parameter::Id(location_id),
            Parameter::Text(target.to_owned()),
            Parameter::Time(since),
        ],
    )
    .await?;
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
fn worker_claims(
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

/// Each run's `scheduler/<run>` invocation that recorded a decision its location delivers, a bounded number of runs per statement.
async fn scheduler_decisions(
    mut transaction: ControlTransaction,
    ended: &[(Uuid, DateTime<Utc>)],
) -> Result<(ControlTransaction, Vec<RecallDeliveryInvocation>), ControlError> {
    let kinds: String = delivered_scheduler_events();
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
        (transaction, rows) = query(
            transaction,
            &format!(
                "SELECT invocation_id, MIN(invocation_started_at) AS invocation_started_at FROM recall_events \
                 WHERE invocation_id IN ({}) AND event_type IN ({kinds}) GROUP BY invocation_id",
                Parameter::placeholders(1..=chunk.len())
            ),
            schedulers
                .iter()
                .map(|(invocation_id, _, _)| Parameter::Text(invocation_id.clone()))
                .collect(),
        )
        .await?;
        deliveries.extend(owned_invocations(&rows, &schedulers));
    }
    Ok((transaction, deliveries))
}

/// The delivered scheduler event types, quoted for an SQL `IN` list.
pub(crate) fn delivered_scheduler_events() -> String {
    DELIVERED_SCHEDULER_EVENTS
        .map(|kind| format!("'{kind}'"))
        .join(",")
}

/// The invocations stored under the claims, a bounded number of claims per statement.
async fn claimed_invocations<H: RunHost>(
    mut transaction: ControlTransaction,
    workers: &[(String, Uuid, DateTime<Utc>)],
) -> Result<(ControlTransaction, Vec<RecallDeliveryInvocation>), ControlError> {
    let mut deliveries: Vec<RecallDeliveryInvocation> = Vec::new();
    for chunk in workers.chunks(RECALL_DELIVERY_CLAIMS_PER_STATEMENT) {
        let rows;
        (transaction, rows) = query(
            transaction,
            &claims_query::<H>(chunk.len()),
            claims_parameters(chunk),
        )
        .await?;
        deliveries.extend(owned_invocations(&rows, chunk));
    }
    Ok((transaction, deliveries))
}

/// Each invocation once, with its earliest start, stored under any of `claims` namespaces: the namespace itself and `worker/<claim>/<session>`, whose byte-ordered range reads the index. An invocation counts when any of its rows remains.
fn claims_query<H: RunHost>(claims: usize) -> String {
    let filter: String = (0..claims)
        .map(|claim| {
            let first = claim * 3 + 1;
            format!(
                "invocation_id=${first} OR (invocation_id>${} AND invocation_id<${})",
                first + 1,
                first + 2
            )
        })
        .collect::<Vec<_>>()
        .join(" OR ");
    let selects: Vec<String> = H::invocation_tables()
        .iter()
        .map(|table| {
            format!("SELECT invocation_id, invocation_started_at FROM {table} WHERE {filter}")
        })
        .collect();
    format!(
        "SELECT invocation_id, MIN(invocation_started_at) AS invocation_started_at \
         FROM ({}) stored GROUP BY invocation_id ORDER BY invocation_id",
        selects.join(" UNION ")
    )
}

/// Each namespace, the start of its sessions' range, and the end of it.
fn claims_parameters(workers: &[(String, Uuid, DateTime<Utc>)]) -> Vec<Parameter> {
    let mut parameters: Vec<Parameter> = Vec::with_capacity(workers.len() * 3);
    for (namespace, _, _) in workers {
        parameters.extend([
            Parameter::Text(namespace.clone()),
            Parameter::Text(format!("{namespace}/")),
            Parameter::Text(format!("{namespace}0")),
        ]);
    }
    parameters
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
