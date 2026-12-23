//! Node lifecycle projections adjust bounded counters instead of rescanning nodes per event.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::json;

use dagnet_server::runs::constants::{NODE_PENDING, NODE_RUNNING};

use crate::run_core::runs::models::{ChangeView, FinishedNodeView, PlannedNodes};
use crate::run_core::runs::types::{ChangeRequestFields, RunChangeKind, RunHost};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

pub(crate) async fn project_node<Q: ChangeRequestFields>(
    transaction: ControlTransaction,
    (request, counts): (&Q, &BTreeMap<String, i64>),
    cursor: i64,
) -> Result<ControlTransaction, ControlError> {
    let (node, status, (rows, table_rows, no_change), (error, warning_count), skipped, action) =
        match request.change().view() {
            ChangeView::NodeStarted { node_key } => (
                node_key,
                NODE_RUNNING,
                (None, None, None),
                (None, 0),
                None,
                None,
            ),
            ChangeView::NodeFinished(FinishedNodeView {
                node_key,
                outcome,
                rows_affected,
                table_rows,
                no_change_reason,
                error_code,
                skipped_because_of,
                action,
                warning_count,
                ..
            }) => (
                node_key,
                outcome.as_str(),
                (
                    rows_affected,
                    table_rows,
                    no_change_reason.map(str::to_owned),
                ),
                (
                    error_code.map(str::to_owned),
                    i64::try_from(warning_count).unwrap_or(i64::MAX),
                ),
                skipped_because_of.map(str::to_owned),
                action,
            ),
            _ => {
                return Err(ControlError::Invalid(
                    "node projection requires a node event".into(),
                ));
            }
        };
    let now = transaction.now;
    let (transaction, nodes) = query(
        transaction,
        "SELECT status FROM {prefix}run_nodes WHERE run_id=$1 AND node_key=$2 AND kind='node'",
        vec![
            Parameter::Id(request.run_id()),
            Parameter::Text(node.to_owned()),
        ],
    )
    .await?;
    let mut counts = counts.clone();
    let (transaction, previous): (ControlTransaction, String) = match nodes
        .first()
        .and_then(|row| row.get("status"))
        .and_then(serde_json::Value::as_str)
    {
        Some(previous) => (transaction, previous.to_owned()),
        None => {
            return Err(ControlError::Invalid(
                "node is not one of the run's nodes".into(),
            ));
        }
    };
    let previous: &str = &previous;
    if previous != NODE_PENDING && (previous != NODE_RUNNING || status == NODE_RUNNING) {
        return Err(ControlError::Invalid(
            "node change is inconsistent with its current outcome".into(),
        ));
    }
    let old = counts
        .get_mut(previous)
        .ok_or_else(|| ControlError::Invalid("node counter is missing".into()))?;
    *old -= 1;
    if *old < 0 {
        return Err(ControlError::Invalid("node counter is negative".into()));
    }
    if *old == 0 {
        counts.remove(previous);
    }
    *counts.entry(status.into()).or_default() += 1;
    let (transaction, _) = query(transaction,
        "UPDATE {prefix}run_nodes SET status=$1, started_at=CASE WHEN $1='running' THEN $2 ELSE started_at END, \
         ended_at=$3, rows_affected=$4, error_code=$5, skipped_because_of=$6, table_rows=$9, no_change_reason=$10, action=$11, \
         changed_storage_id=$12, warning_count=$13 WHERE run_id=$7 AND node_key=$8 AND kind='node'",
        vec![Parameter::Text(status.into()), Parameter::Time(now), Parameter::OptionalTime((status != NODE_RUNNING).then_some(now)),
            optional_integer(rows),
            Parameter::OptionalText(error), Parameter::OptionalText(skipped), Parameter::Id(request.run_id()), Parameter::Text(node.to_owned()),
            optional_integer(table_rows), Parameter::OptionalText(no_change), Parameter::OptionalText(action.map(str::to_owned)),
            Parameter::Integer(cursor), Parameter::Integer(warning_count)]).await?;
    let (transaction, _) = query(
        transaction,
        "UPDATE {prefix}runs SET node_counts_json=$1 WHERE run_id=$2",
        vec![
            Parameter::Json(json!(counts)),
            Parameter::Id(request.run_id()),
        ],
    )
    .await?;
    Ok(transaction)
}

/// A clone's or janitor's plan becomes the run's nodes before any starts: pending nodes outside it leave the run, and its nodes the run lacks join it, which only a janitor's may.
pub(crate) async fn project_planned<H: RunHost>(
    transaction: ControlTransaction,
    (run_id, node_keys): (uuid::Uuid, &BTreeSet<String>),
) -> Result<ControlTransaction, ControlError> {
    let (transaction, runs) = query(
        transaction,
        "SELECT request_json FROM {prefix}runs WHERE run_id=$1",
        vec![Parameter::Id(run_id)],
    )
    .await?;
    let Some(run) = runs.first() else {
        return Err(ControlError::Invalid("run does not exist".into()));
    };
    let frozen: H::Request = serde_json::from_value(run["request_json"].clone())
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    let planned = H::planned_nodes(&frozen);
    if planned == PlannedNodes::Fixed {
        return Err(ControlError::Invalid(
            "only a clone or janitor run reports its plan's nodes".into(),
        ));
    }
    let (transaction, rows) = query(
        transaction,
        "SELECT node_key, status, started_at FROM {prefix}run_nodes WHERE run_id=$1 AND kind='node'",
        vec![Parameter::Id(run_id)],
    )
    .await?;
    if rows.iter().any(|row| !row["started_at"].is_null()) {
        return Err(ControlError::Invalid(
            "a run reports its plan's nodes before any of them starts".into(),
        ));
    }
    let present: BTreeSet<&str> = rows
        .iter()
        .filter_map(|row| row["node_key"].as_str())
        .collect();
    let joining: Vec<&String> = node_keys
        .iter()
        .filter(|key| !present.contains(key.as_str()))
        .collect();
    if planned == PlannedNodes::Narrowed && !joining.is_empty() {
        return Err(ControlError::Invalid(
            "node is outside the frozen run selection".into(),
        ));
    }
    let mut transaction = transaction;
    for row in &rows {
        let (Some(key), Some(NODE_PENDING)) = (row["node_key"].as_str(), row["status"].as_str())
        else {
            continue;
        };
        if !node_keys.contains(key) {
            (transaction, _) = query(
                transaction,
                "DELETE FROM {prefix}run_nodes WHERE run_id=$1 AND node_key=$2 AND kind='node'",
                vec![Parameter::Id(run_id), Parameter::Text(key.to_owned())],
            )
            .await?;
        }
    }
    for key in joining {
        (transaction, _) = query(
            transaction,
            "INSERT INTO {prefix}run_nodes (run_id, node_key, status, writes, kind) VALUES ($1,$2,$3,TRUE,'node')",
            vec![Parameter::Id(run_id), Parameter::Text(key.clone()), Parameter::Text(NODE_PENDING.into())],
        )
        .await?;
    }
    Ok(transaction)
}

/// `value` as an integer parameter, or an integer-typed NULL.
fn optional_integer(value: Option<i64>) -> Parameter {
    value.map_or(
        Parameter::Null(dagnet_store::store::models::NullKind::Integer),
        Parameter::Integer,
    )
}
