//! Lifecycle authority checks precede fact publication and physical claim release.

use std::collections::{BTreeMap, BTreeSet};

use crate::run_core::runs::_helpers::groups::selection::upstream_outcomes;
use crate::run_core::runs::main::execution::intended_roots::intended_roots;
use crate::run_core::runs::main::execution::run_verdict::run_verdict;
use crate::run_core::runs::models::NodeOutcome;
use crate::runs::models::{RunChange, RunChangeRequest, RunRequest};
use dagnet_server::runs::models::RunAuthority;
use dagnet_server::runs::models::RunOutcome;
use dagnet_server::runs::models::Transition;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

pub(crate) fn validate_authority(
    authority: RunAuthority<'_>,
    request: &RunChangeRequest,
) -> Result<(), ControlError> {
    let allowed = match authority {
        RunAuthority::Scheduler(_) => !matches!(
            request.change,
            RunChange::CancelRequested { .. }
                | RunChange::ForceCancelRequested { .. }
                | RunChange::Started
                | RunChange::NodeStarted { .. }
                | RunChange::NodeProgress { .. }
                | RunChange::NodeLog { .. }
                | RunChange::NodeStopping { .. }
                | RunChange::NodeFinished { .. }
                | RunChange::CheckStarted { .. }
                | RunChange::CheckFinished { .. }
                | RunChange::Compiled { .. }
                | RunChange::Planned { .. }
                | RunChange::ClaimsReleased { .. }
                | RunChange::WarehouseUser { .. }
                | RunChange::UntaggedStatements { .. }
                | RunChange::WarehouseDeadline { .. }
                | RunChange::LostRunBlockCleared { .. }
                | RunChange::StatementsConfirmedStopped { .. }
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
                        | RunChange::NodeStopping { .. }
                        | RunChange::NodeFinished { .. }
                        | RunChange::CheckStarted { .. }
                        | RunChange::CheckFinished { .. }
                        | RunChange::Compiled { .. }
                        | RunChange::Planned { .. }
                        | RunChange::Recovered
                        | RunChange::ClaimsReleased { .. }
                        | RunChange::AuditFailuresIgnored { .. }
                        | RunChange::WarehouseUser { .. }
                        | RunChange::UntaggedStatements { .. }
                        | RunChange::WarehouseDeadline { .. }
                        | RunChange::LostRunBlockCleared { .. }
                        | RunChange::SinkDeliveries { .. }
                        | RunChange::NodesHeldBack { .. }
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
                | RunChange::ForceCancelRequested { actor, reason }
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

pub(crate) fn transition(request: &RunChangeRequest) -> Transition<'_> {
    match &request.change {
        RunChange::LaunchFailed { .. } => Transition::LaunchFailed,
        RunChange::StatementsConfirmedStopped { .. } => Transition::Invalid,
        RunChange::Launched { .. } | RunChange::WorkerSignalled { .. } => Transition::Claimed,
        RunChange::LaunchRetrying { .. }
        | RunChange::LaunchInterrupted { .. }
        | RunChange::Started => Transition::Starting,
        RunChange::NodeStarted { .. }
        | RunChange::NodeProgress { .. }
        | RunChange::NodeLog { .. }
        | RunChange::NodeStopping { .. }
        | RunChange::NodeFinished { .. }
        | RunChange::CheckStarted { .. }
        | RunChange::CheckFinished { .. }
        | RunChange::Compiled { .. }
        | RunChange::Planned { .. }
        | RunChange::ClaimsReleased { .. }
        | RunChange::AuditFailuresIgnored { .. }
        | RunChange::WarehouseUser { .. }
        | RunChange::UntaggedStatements { .. }
        | RunChange::WarehouseDeadline { .. }
        | RunChange::LostRunBlockCleared { .. }
        | RunChange::SinkDeliveries { .. }
        | RunChange::NodesHeldBack { .. } => Transition::Progress,

        RunChange::WorkerLost { worker_id, .. } => Transition::WorkerLost(*worker_id),
        RunChange::Unresponsive => Transition::Unresponsive,
        RunChange::Recovered => Transition::Recovered,
        RunChange::CancelRequested { reason, .. } => Transition::Cancel {
            forced: false,
            reason,
        },
        RunChange::ForceCancelRequested { reason, .. } => Transition::Cancel {
            forced: true,
            reason,
        },
        RunChange::Finished { outcome, .. } => Transition::Finish {
            requires_worker: !matches!(outcome, RunOutcome::Failed | RunOutcome::Cancelled),
        },
    }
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
        "SELECT node_key, status, skipped_because_of FROM {prefix}run_nodes WHERE run_id=$1 AND kind='node'",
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
        let (transaction, rows) = query(
            transaction,
            "SELECT request_json FROM {prefix}runs WHERE run_id=$1",
            vec![Parameter::Id(request.run_id)],
        )
        .await?;
        let run: RunRequest = rows
            .into_iter()
            .next()
            .map(|row| serde_json::from_value(row["request_json"].clone()))
            .transpose()
            .map_err(|error| ControlError::Invalid(error.to_string()))?
            .ok_or_else(mismatch)?;
        let (transaction, upstream) =
            upstream_outcomes::<crate::runs::models::SqlRunHost>(transaction, &run).await?;
        (transaction, intended_roots(&upstream))
    } else {
        (transaction, BTreeSet::new())
    };
    if run_verdict(&nodes, &intended).0 != outcome {
        return Err(mismatch());
    }
    Ok(transaction)
}
