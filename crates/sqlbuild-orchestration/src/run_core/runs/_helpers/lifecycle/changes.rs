//! Lifecycle authority checks precede fact publication and physical claim release.

use std::collections::{BTreeMap, BTreeSet};

use crate::run_core::runs::main::execution::intended_roots::intended_roots;
use crate::run_core::runs::main::execution::run_verdict::run_verdict;
use crate::run_core::runs::main::groups::upstream_outcomes::upstream_outcomes;
use crate::run_core::runs::models::ChangeView;
use crate::run_core::runs::models::NodeOutcome;
use crate::run_core::runs::types::{ChangeRequestFields, RunChangeKind, RunHost};
use dagnet_server::runs::models::RunAuthority;
use dagnet_server::runs::models::RunOutcome;
use dagnet_server::runs::models::Transition;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

pub(crate) fn validate_authority<Q: ChangeRequestFields>(
    authority: RunAuthority<'_>,
    request: &Q,
) -> Result<(), ControlError> {
    let allowed = match authority {
        RunAuthority::Scheduler(_) => !matches!(
            request.change().view(),
            ChangeView::CancelRequested { .. }
                | ChangeView::ForceCancelRequested { .. }
                | ChangeView::Started
                | ChangeView::NodeStarted { .. }
                | ChangeView::NodeProgress { .. }
                | ChangeView::NodeLog { .. }
                | ChangeView::NodeStopping { .. }
                | ChangeView::NodeFinished { .. }
                | ChangeView::CheckStarted { .. }
                | ChangeView::CheckFinished { .. }
                | ChangeView::Compiled { .. }
                | ChangeView::Planned { .. }
                | ChangeView::ClaimsReleased { .. }
                | ChangeView::WarehouseUser { .. }
                | ChangeView::UntaggedStatements { .. }
                | ChangeView::WarehouseDeadline { .. }
                | ChangeView::LostRunBlockCleared { .. }
                | ChangeView::StatementsConfirmedStopped { .. }
        ),
        RunAuthority::Worker { run_id, claim_id } => {
            run_id == request.run_id()
                && request.claim_id() == Some(claim_id)
                && matches!(
                    request.change().view(),
                    ChangeView::Started
                        | ChangeView::NodeStarted { .. }
                        | ChangeView::NodeProgress { .. }
                        | ChangeView::NodeLog { .. }
                        | ChangeView::NodeStopping { .. }
                        | ChangeView::NodeFinished { .. }
                        | ChangeView::CheckStarted { .. }
                        | ChangeView::CheckFinished { .. }
                        | ChangeView::Compiled { .. }
                        | ChangeView::Planned { .. }
                        | ChangeView::Recovered
                        | ChangeView::ClaimsReleased { .. }
                        | ChangeView::AuditFailuresIgnored { .. }
                        | ChangeView::WarehouseUser { .. }
                        | ChangeView::UntaggedStatements { .. }
                        | ChangeView::WarehouseDeadline { .. }
                        | ChangeView::LostRunBlockCleared { .. }
                        | ChangeView::Report
                        | ChangeView::NodesHeldBack { .. }
                        | ChangeView::Finished {
                            outcome: RunOutcome::Success
                                | RunOutcome::Warn
                                | RunOutcome::Failed
                                | RunOutcome::Cancelled,
                            ..
                        }
                )
        }
        RunAuthority::Operator(context) => {
            matches!(request.change().view(), ChangeView::CancelRequested { actor, reason }
                | ChangeView::ForceCancelRequested { actor, reason }
                if !context.actor.trim().is_empty() && context.actor == actor
                    && !context.granting_role.trim().is_empty() && !reason.trim().is_empty())
        }
    };
    if !allowed {
        return Err(ControlError::Invalid(
            "authority cannot publish this run change".into(),
        ));
    }
    let uncoded_failure = matches!(
        request.change().view(),
        ChangeView::Finished {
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

pub(crate) fn transition<Q: ChangeRequestFields>(request: &Q) -> Transition<'_> {
    match request.change().view() {
        ChangeView::LaunchFailed { .. } => Transition::LaunchFailed,
        ChangeView::StatementsConfirmedStopped { .. } => Transition::Invalid,
        ChangeView::Launched { .. } | ChangeView::WorkerSignalled { .. } => Transition::Claimed,
        ChangeView::LaunchRetrying { .. }
        | ChangeView::LaunchInterrupted { .. }
        | ChangeView::Started => Transition::Starting,
        ChangeView::NodeStarted { .. }
        | ChangeView::NodeProgress { .. }
        | ChangeView::NodeLog { .. }
        | ChangeView::NodeStopping { .. }
        | ChangeView::NodeFinished { .. }
        | ChangeView::CheckStarted { .. }
        | ChangeView::CheckFinished { .. }
        | ChangeView::Compiled { .. }
        | ChangeView::Planned { .. }
        | ChangeView::ClaimsReleased { .. }
        | ChangeView::AuditFailuresIgnored { .. }
        | ChangeView::WarehouseUser { .. }
        | ChangeView::UntaggedStatements { .. }
        | ChangeView::WarehouseDeadline { .. }
        | ChangeView::LostRunBlockCleared { .. }
        | ChangeView::Report
        | ChangeView::NodesHeldBack { .. } => Transition::Progress,

        ChangeView::WorkerLost { worker_id } => Transition::WorkerLost(worker_id),
        ChangeView::Unresponsive => Transition::Unresponsive,
        ChangeView::Recovered => Transition::Recovered,
        ChangeView::CancelRequested { reason, .. } => Transition::Cancel {
            forced: false,
            reason,
        },
        ChangeView::ForceCancelRequested { reason, .. } => Transition::Cancel {
            forced: true,
            reason,
        },
        ChangeView::Finished { outcome, .. } => Transition::Finish {
            requires_worker: !matches!(outcome, RunOutcome::Failed | RunOutcome::Cancelled),
        },
    }
}

/// A successful finish must be the outcome the run's settled node facts give, by the rule the worker applies.
pub(crate) async fn check_finish<H: RunHost, Q: ChangeRequestFields>(
    transaction: ControlTransaction,
    request: &Q,
) -> Result<ControlTransaction, ControlError> {
    let ChangeView::Finished {
        outcome: outcome @ (RunOutcome::Success | RunOutcome::Warn),
        ..
    } = request.change().view()
    else {
        return Ok(transaction);
    };
    let (transaction, rows) = query(
        transaction,
        "SELECT node_key, status, skipped_because_of FROM {prefix}run_nodes WHERE run_id=$1 AND kind='node'",
        vec![Parameter::Id(request.run_id())],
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
            vec![Parameter::Id(request.run_id())],
        )
        .await?;
        let run: H::Request = rows
            .into_iter()
            .next()
            .map(|row| serde_json::from_value(row["request_json"].clone()))
            .transpose()
            .map_err(|error| ControlError::Invalid(error.to_string()))?
            .ok_or_else(mismatch)?;
        let (transaction, upstream) = upstream_outcomes::<H>(transaction, &run).await?;
        (transaction, intended_roots(&upstream))
    } else {
        (transaction, BTreeSet::new())
    };
    if run_verdict(&nodes, &intended).0 != outcome {
        return Err(mismatch());
    }
    Ok(transaction)
}
