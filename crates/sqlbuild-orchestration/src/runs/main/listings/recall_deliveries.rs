//! The worker invocations of a location target's finished runs that the server still holds, for the location to copy into the target's Recall store.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use sqlbuild_recall::schema::constants::INVOCATION_TABLES;
use sqlbuild_recall::schema::main::table_spec::table_spec;
use uuid::Uuid;

use crate::runs::constants::RECALL_DELIVERY_CLAIMS_PER_STATEMENT;
use crate::runs::main::listings::runs_invocations::runs_invocations;
use crate::runs::models::RecallDeliveryInvocation;
use crate::store::errors::ControlError;
use crate::store::main::begin::begin;
use crate::store::main::commit::commit;
use crate::store::main::query::query;
use crate::store::models::{ControlStore, ControlTransaction, Parameter, TransactionMode};

/// Runs that ended at or after `since`, oldest first; each invocation once, with its earliest start. An invocation counts when any of its rows remains, so one whose worker never wrote its invocations row is listed too.
pub async fn recall_deliveries(
    store: &ControlStore,
    (location_id, target): (Uuid, &str),
    since: DateTime<Utc>,
) -> Result<Vec<RecallDeliveryInvocation>, ControlError> {
    let transaction = begin(store, TransactionMode::Read).await?;
    let (transaction, runs) = query(
        transaction,
        "SELECT run_id, ended_at FROM sqb_runs WHERE location_id=$1 AND target=$2 \
         AND ended_at IS NOT NULL AND ended_at>=$3 ORDER BY ended_at, run_id",
        vec![
            Parameter::Id(location_id),
            Parameter::Text(target.to_owned()),
            Parameter::Time(since),
        ],
    )
    .await?;
    let mut ended: Vec<(Uuid, DateTime<Utc>)> = Vec::with_capacity(runs.len());
    for run in runs {
        let run_id = Uuid::parse_str(run["run_id"].as_str().unwrap_or_default())
            .map_err(|error| ControlError::Schema(format!("stored run ID: {error}")))?;
        let ended_at = DateTime::parse_from_rfc3339(run["ended_at"].as_str().unwrap_or_default())
            .map_err(|error| ControlError::Schema(format!("stored run end: {error}")))?
            .to_utc();
        ended.push((run_id, ended_at));
    }
    let run_ids: Vec<Uuid> = ended.iter().map(|(run_id, _)| *run_id).collect();
    let (mut transaction, namespaces) = runs_invocations(transaction, &run_ids).await?;
    let workers: Vec<(String, Uuid, DateTime<Utc>)> = ended
        .iter()
        .flat_map(|(run_id, ended_at)| {
            namespaces
                .get(run_id)
                .into_iter()
                .flatten()
                .filter(|namespace| namespace.starts_with("worker/"))
                .map(|namespace| (namespace.clone(), *run_id, *ended_at))
        })
        .collect();
    let mut deliveries: Vec<RecallDeliveryInvocation> = Vec::new();
    for chunk in workers.chunks(RECALL_DELIVERY_CLAIMS_PER_STATEMENT) {
        let found;
        (transaction, found) = claimed_invocations(transaction, chunk).await?;
        deliveries.extend(found);
    }
    commit(transaction).await?;
    deliveries.sort_by(|left, right| {
        (left.run_ended_at, &left.invocation_id).cmp(&(right.run_ended_at, &right.invocation_id))
    });
    Ok(deliveries)
}

/// The invocations stored under each `worker/<claim>` namespace: the namespace itself and `worker/<claim>/<session>`, whose byte-ordered range reads the index.
async fn claimed_invocations(
    transaction: ControlTransaction,
    workers: &[(String, Uuid, DateTime<Utc>)],
) -> Result<(ControlTransaction, Vec<RecallDeliveryInvocation>), ControlError> {
    let mut parameters: Vec<Parameter> = Vec::with_capacity(workers.len() * 3);
    let mut ranges: Vec<String> = Vec::with_capacity(workers.len());
    for (namespace, _, _) in workers {
        let first = parameters.len() + 1;
        parameters.extend([
            Parameter::Text(namespace.clone()),
            Parameter::Text(format!("{namespace}/")),
            Parameter::Text(format!("{namespace}0")),
        ]);
        ranges.push(format!(
            "invocation_id=${first} OR (invocation_id>${} AND invocation_id<${})",
            first + 1,
            first + 2
        ));
    }
    let filter: String = ranges.join(" OR ");
    let selects: Vec<String> = INVOCATION_TABLES
        .iter()
        .map(|table| {
            format!(
                "SELECT invocation_id, invocation_started_at FROM {} WHERE {filter}",
                table_spec(*table).name
            )
        })
        .collect();
    let (transaction, rows) = query(
        transaction,
        &format!(
            "SELECT invocation_id, MIN(invocation_started_at) AS invocation_started_at \
             FROM ({}) stored GROUP BY invocation_id ORDER BY invocation_id",
            selects.join(" UNION ")
        ),
        parameters,
    )
    .await?;
    let mut owners: BTreeMap<&str, (Uuid, DateTime<Utc>)> = BTreeMap::new();
    for (namespace, run_id, ended_at) in workers {
        owners.insert(namespace, (*run_id, *ended_at));
    }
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
    Ok((transaction, found))
}
