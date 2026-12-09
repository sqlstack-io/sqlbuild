//! Lifecycle authority checks precede fact publication and physical claim release.

use std::collections::BTreeMap;

use uuid::Uuid;

use crate::runs::_helpers::groups::selection::skipped_nodes;
use crate::runs::main::execution::run_verdict::run_verdict;
use crate::runs::models::{
    ChangingRun, NodeOutcome, RunAuthority, RunChange, RunChangeRequest, RunOutcome, RunRequest,
    RunStatus,
};
use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::models::{ControlTransaction, Parameter};
use crate::store::types::Row;

/// A launch-response observation is append-only even after completion, but requires recorded ownership.
pub(crate) async fn check_launch_claim(
    transaction: ControlTransaction,
    request: &RunChangeRequest,
) -> Result<ControlTransaction, ControlError> {
    let claim_id = request.claim_id.ok_or_else(|| {
        ControlError::Invalid("launch observation requires a recorded claim".into())
    })?;
    let (transaction, rows) = query(
        transaction,
        "SELECT payload FROM recall_events WHERE event_id=$1 AND run_id=$2 \
         AND event_type='run_claimed' AND producer='scheduler' AND invocation_id=$3",
        vec![
            Parameter::Text(claim_id.to_string()),
            Parameter::Text(request.run_id.to_string()),
            Parameter::Text(format!("scheduler/{}", request.run_id)),
        ],
    )
    .await?;
    let recorded = rows.first().map(|row| &row["payload"]["claim"]);
    if recorded.is_none_or(|claim| {
        claim["claim_id"] != claim_id.to_string()
            || claim["request"]["run_id"] != request.run_id.to_string()
    }) {
        return Err(ControlError::Invalid(
            "launch observation does not belong to a recorded claim".into(),
        ));
    }
    Ok(transaction)
}

/// A retry matches on its stored `change`; derived fields such as resource columns vary by server version.
pub(crate) fn validate_retry(
    previous: &Row,
    request: &RunChangeRequest,
    body: &serde_json::Value,
) -> Result<(), ControlError> {
    let change =
        |payload: Option<&serde_json::Value>| payload.and_then(|p| p.get("change")).cloned();
    if change(previous.get("payload")).is_none()
        || change(previous.get("payload")) != change(Some(body))
        || previous
            .get("invocation_id")
            .and_then(serde_json::Value::as_str)
            != Some(format!("scheduler/{}", request.run_id).as_str())
    {
        return Err(ControlError::Invalid(
            "run change event ID already has different content".into(),
        ));
    }
    Ok(())
}

pub(crate) fn validate_authority(
    authority: RunAuthority<'_>,
    request: &RunChangeRequest,
) -> Result<(), ControlError> {
    let allowed = match authority {
        RunAuthority::Scheduler(_) => !matches!(
            request.change,
            RunChange::CancelRequested { .. }
                | RunChange::Started
                | RunChange::NodeStarted { .. }
                | RunChange::NodeProgress { .. }
                | RunChange::NodeLog { .. }
                | RunChange::NodeFinished { .. }
                | RunChange::CheckStarted { .. }
                | RunChange::CheckFinished { .. }
                | RunChange::Compiled { .. }
                | RunChange::Planned { .. }
                | RunChange::ClaimsReleased { .. }
        ),
        RunAuthority::Worker { run_id, claim_id } => {
            run_id == request.run_id
                && request.claim_id == Some(claim_id)
                && matches!(
                    request.change,
                    RunChange::Started
                        | RunChange::NodeStarted { .. }
                        | RunChange::NodeProgress { .. }
                        | RunChange::NodeLog { .. }
                        | RunChange::NodeFinished { .. }
                        | RunChange::CheckStarted { .. }
                        | RunChange::CheckFinished { .. }
                        | RunChange::Compiled { .. }
                        | RunChange::Planned { .. }
                        | RunChange::Recovered
                        | RunChange::ClaimsReleased { .. }
                        | RunChange::AuditFailuresIgnored { .. }
                        | RunChange::SinkDeliveries { .. }
                        | RunChange::Finished {
                            outcome: RunOutcome::Success
                                | RunOutcome::Warn
                                | RunOutcome::Failed
                                | RunOutcome::Cancelled,
                            ..
                        }
                )
        }
        RunAuthority::Operator(context) => {
            matches!(&request.change, RunChange::CancelRequested { actor, reason }
                if !context.actor.trim().is_empty() && context.actor == *actor
                    && !context.granting_role.trim().is_empty() && !reason.trim().is_empty())
        }
    };
    if !allowed {
        return Err(ControlError::Invalid(
            "authority cannot publish this run change".into(),
        ));
    }
    let uncoded_failure = matches!(
        request.change,
        RunChange::Finished {
            outcome: RunOutcome::Failed,
            reason_code: None,
            ..
        }
    );
    if uncoded_failure && matches!(authority, RunAuthority::Scheduler(_)) {
        return Err(ControlError::Invalid(
            "the server ends a run failed only with a reason code".into(),
        ));
    }
    Ok(())
}

pub(crate) fn validate_change(
    state: &ChangingRun,
    request: &RunChangeRequest,
) -> Result<(), ControlError> {
    use RunStatus::{Launched, Queued, Running, Unresponsive};
    if !matches!(state.status, Queued | Launched | Running | Unresponsive) {
        return Err(ControlError::Invalid("terminal runs cannot change".into()));
    }
    if !matches!(request.change, RunChange::CancelRequested { .. })
        && request.claim_id != state.worker_instance
    {
        return Err(ControlError::Invalid(
            "run change does not belong to the current claim".into(),
        ));
    }
    let valid = match request.change {
        RunChange::LaunchFailed { .. } => false,
        RunChange::Launched { .. } => state.worker_instance.is_some(),
        RunChange::Started => {
            state.worker_instance.is_some() && matches!(state.status, Queued | Launched)
        }
        RunChange::NodeStarted { .. }
        | RunChange::NodeProgress { .. }
        | RunChange::NodeLog { .. }
        | RunChange::NodeFinished { .. }
        | RunChange::CheckStarted { .. }
        | RunChange::CheckFinished { .. }
        | RunChange::Compiled { .. }
        | RunChange::Planned { .. }
        | RunChange::ClaimsReleased { .. }
        | RunChange::AuditFailuresIgnored { .. }
        | RunChange::SinkDeliveries { .. } => {
            matches!(state.status, Running | Unresponsive)
        }
        RunChange::WorkerLost { worker_id, .. } => {
            matches!(state.status, Running | Unresponsive)
                && state.worker_instance == Some(worker_id)
        }
        RunChange::Unresponsive => state.status == Running,
        RunChange::Recovered => state.status == Unresponsive,
        RunChange::CancelRequested { .. } => state.cancel_requested_at.is_none(),
        RunChange::Finished { outcome, .. } => {
            state.worker_instance.is_some()
                || matches!(outcome, RunOutcome::Failed | RunOutcome::Cancelled)
        }
    };
    if !valid {
        return Err(ControlError::Invalid(
            "run change is inconsistent with the current lifecycle".into(),
        ));
    }
    Ok(())
}

/// A successful finish must be the outcome the run's settled node facts give, by the rule the worker applies.
pub(crate) async fn check_finish(
    transaction: ControlTransaction,
    request: &RunChangeRequest,
) -> Result<ControlTransaction, ControlError> {
    let RunChange::Finished {
        outcome: outcome @ (RunOutcome::Success | RunOutcome::Warn),
        ..
    } = request.change
    else {
        return Ok(transaction);
    };
    let (transaction, rows) = query(
        transaction,
        "SELECT node_key, status, skipped_because_of FROM sqb_run_nodes WHERE run_id=$1 AND kind='node'",
        vec![Parameter::Id(request.run_id)],
    )
    .await?;
    let mismatch =
        || ControlError::Invalid("run outcome does not match its completed node facts".into());
    let nodes = rows
        .into_iter()
        .map(|row| {
            let settled: NodeOutcome =
                serde_json::from_value(row["status"].clone()).map_err(|_| mismatch())?;
            let key = row["node_key"].as_str().unwrap_or_default().to_owned();
            let cause = row["skipped_because_of"].as_str().map(str::to_owned);
            Ok((key, (settled, cause)))
        })
        .collect::<Result<BTreeMap<_, _>, ControlError>>()?;
    let elsewhere = nodes.iter().any(|(key, (_, cause))| {
        cause
            .as_ref()
            .is_some_and(|cause| cause != key && !nodes.contains_key(cause))
    });
    let (transaction, intended) = if elsewhere {
        intended_skips(transaction, request.run_id).await?
    } else {
        (transaction, BTreeMap::new())
    };
    if run_verdict(&nodes, &intended).0 != outcome {
        return Err(mismatch());
    }
    Ok(transaction)
}

/// The roots another member of run `run_id`'s group did not run on purpose, as its worker was told them.
async fn intended_skips(
    transaction: ControlTransaction,
    run_id: Uuid,
) -> Result<(ControlTransaction, BTreeMap<String, Option<String>>), ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT request_json FROM sqb_runs WHERE run_id=$1",
        vec![Parameter::Id(run_id)],
    )
    .await?;
    let Some(row) = rows.into_iter().next() else {
        return Ok((transaction, BTreeMap::new()));
    };
    let request: RunRequest = serde_json::from_value(row["request_json"].clone())
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    let (transaction, skipped) = skipped_nodes(transaction, &request).await?;
    Ok((transaction, skipped.intended))
}
