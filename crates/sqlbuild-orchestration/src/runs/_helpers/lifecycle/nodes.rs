//! Node lifecycle projections adjust bounded counters instead of rescanning nodes per event.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::json;

use crate::runs::_helpers::lifecycle::projection::count_nodes;
use crate::runs::constants::{NODE_PENDING, NODE_RUNNING, NODES_PER_STATEMENT};
use crate::runs::models::{NodeAction, RunChange, RunChangeRequest, RunCommand, RunRequest};
use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::models::{ControlTransaction, Parameter};

pub(crate) async fn project_node(
    transaction: ControlTransaction,
    request: &RunChangeRequest,
    counts: &BTreeMap<String, i64>,
) -> Result<ControlTransaction, ControlError> {
    let (node, status, (rows, table_rows, no_change), error, skipped, action) =
        match &request.change {
            RunChange::NodeStarted { node_key } => {
                (node_key, NODE_RUNNING, (None, None, None), None, None, None)
            }
            RunChange::NodeFinished {
                node_key,
                outcome,
                rows_affected,
                table_rows,
                no_change_reason,
                error_code,
                skipped_because_of,
                action,
                ..
            } => (
                node_key,
                outcome.as_str(),
                (*rows_affected, *table_rows, no_change_reason.clone()),
                error_code.clone(),
                skipped_because_of.clone(),
                action.map(NodeAction::as_str),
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
        "SELECT status FROM sqb_run_nodes WHERE run_id=$1 AND node_key=$2 AND kind='node'",
        vec![Parameter::Id(request.run_id), Parameter::Text(node.clone())],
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
            let transaction = discovered_object(transaction, request.run_id, node).await?;
            *counts.entry(NODE_PENDING.into()).or_default() += 1;
            (transaction, NODE_PENDING.into())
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
        "UPDATE sqb_run_nodes SET status=$1, started_at=CASE WHEN $1='running' THEN $2 ELSE started_at END, \
         ended_at=$3, rows_affected=$4, error_code=$5, skipped_because_of=$6, table_rows=$9, no_change_reason=$10, action=$11 \
         WHERE run_id=$7 AND node_key=$8 AND kind='node'",
        vec![Parameter::Text(status.into()), Parameter::Time(now), Parameter::OptionalTime((status != NODE_RUNNING).then_some(now)),
            optional_integer(rows),
            Parameter::OptionalText(error), Parameter::OptionalText(skipped), Parameter::Id(request.run_id), Parameter::Text(node.clone()),
            optional_integer(table_rows), Parameter::OptionalText(no_change), Parameter::OptionalText(action.map(str::to_owned))]).await?;
    let (transaction, _) = query(
        transaction,
        "UPDATE sqb_runs SET node_counts_json=$1 WHERE run_id=$2",
        vec![
            Parameter::Json(json!(counts)),
            Parameter::Id(request.run_id),
        ],
    )
    .await?;
    Ok(transaction)
}

/// Narrows a clone or janitor run to the nodes its plan holds: every other pending node leaves the run, and a janitor run adds the planned objects it had not listed.
pub(crate) async fn project_planned_nodes(
    transaction: ControlTransaction,
    run_id: uuid::Uuid,
    planned: &BTreeSet<String>,
) -> Result<ControlTransaction, ControlError> {
    let (mut transaction, frozen) = frozen_request(transaction, run_id).await?;
    match frozen.command {
        RunCommand::Clone => {
            if !planned.is_subset(&frozen.selection) {
                return Err(ControlError::Invalid(
                    "node is outside the frozen run selection".into(),
                ));
            }
        }
        RunCommand::Janitor => {}
        _ => {
            return Err(ControlError::Invalid(
                "only clone and janitor runs report their planned nodes".into(),
            ));
        }
    }
    let rows;
    (transaction, rows) = query(
        transaction,
        "SELECT node_key, status FROM sqb_run_nodes WHERE run_id=$1 AND kind='node'",
        vec![Parameter::Id(run_id)],
    )
    .await?;
    let mut listed: BTreeSet<String> = BTreeSet::new();
    let mut unplanned: Vec<String> = Vec::new();
    for row in &rows {
        let Some(node) = row.get("node_key").and_then(serde_json::Value::as_str) else {
            continue;
        };
        listed.insert(node.to_owned());
        if !planned.contains(node)
            && row.get("status").and_then(serde_json::Value::as_str) == Some(NODE_PENDING)
        {
            unplanned.push(node.to_owned());
        }
    }
    for chunk in unplanned.chunks(NODES_PER_STATEMENT) {
        (transaction, _) = query(
            transaction,
            &format!(
                "DELETE FROM sqb_run_nodes WHERE run_id=$1 AND kind='node' AND status='{NODE_PENDING}' AND node_key IN ({})",
                Parameter::placeholders(2..=chunk.len() + 1)
            ),
            std::iter::once(Parameter::Id(run_id))
                .chain(chunk.iter().cloned().map(Parameter::Text))
                .collect(),
        )
        .await?;
    }
    if frozen.command == RunCommand::Janitor {
        for node in planned.difference(&listed) {
            transaction = insert_janitor_node(transaction, run_id, node).await?;
        }
    }
    let counts;
    (transaction, counts) = count_nodes(transaction, run_id).await?;
    let (transaction, _) = query(
        transaction,
        "UPDATE sqb_runs SET node_counts_json=$1 WHERE run_id=$2",
        vec![Parameter::Json(json!(counts)), Parameter::Id(run_id)],
    )
    .await?;
    Ok(transaction)
}

/// Adds an object a janitor found as it went as a pending node; any other run reports only the nodes it froze.
async fn discovered_object(
    transaction: ControlTransaction,
    run_id: uuid::Uuid,
    node: &str,
) -> Result<ControlTransaction, ControlError> {
    let (transaction, frozen) = frozen_request(transaction, run_id).await?;
    if frozen.command != RunCommand::Janitor {
        return Err(ControlError::Invalid(
            "node is outside the frozen run selection".into(),
        ));
    }
    insert_janitor_node(transaction, run_id, node).await
}

async fn frozen_request(
    transaction: ControlTransaction,
    run_id: uuid::Uuid,
) -> Result<(ControlTransaction, RunRequest), ControlError> {
    let (transaction, runs) = query(
        transaction,
        "SELECT request_json FROM sqb_runs WHERE run_id=$1",
        vec![Parameter::Id(run_id)],
    )
    .await?;
    let Some(run) = runs.first() else {
        return Err(ControlError::Invalid("run does not exist".into()));
    };
    let frozen: RunRequest = serde_json::from_value(run["request_json"].clone())
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    Ok((transaction, frozen))
}

async fn insert_janitor_node(
    transaction: ControlTransaction,
    run_id: uuid::Uuid,
    node: &str,
) -> Result<ControlTransaction, ControlError> {
    let (transaction, _) = query(
        transaction,
        "INSERT INTO sqb_run_nodes (run_id, node_key, status, writes, kind) VALUES ($1,$2,$3,TRUE,'node')",
        vec![Parameter::Id(run_id), Parameter::Text(node.to_owned()), Parameter::Text(NODE_PENDING.into())],
    )
    .await?;
    Ok(transaction)
}

/// `value` as an integer parameter, or an integer-typed NULL.
fn optional_integer(value: Option<i64>) -> Parameter {
    value.map_or(
        Parameter::Null(sqlbuild_recall::schema::models::ColumnType::Integer),
        Parameter::Integer,
    )
}
