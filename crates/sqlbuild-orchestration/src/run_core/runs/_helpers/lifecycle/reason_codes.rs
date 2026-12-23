//! Why each run that didn't succeed ended, read from its terminal event rather than stored again.

use std::collections::{BTreeMap, BTreeSet};

use uuid::Uuid;

use sqlbuild_core::event_export::constants::VERSION_SKIPPED_EVENT_TYPE;

use crate::run_core::runs::constants::{RUN_TERMINATED_EVENT, WORKER_SIGNALLED_EVENT};
use crate::run_core::runs::models::{ChangeView, RunKind, RunReasonCode};
use crate::run_core::runs::types::{
    ChangeRequestFields, RunChangeKind, RunRecordFields, SchedulerEvent,
};
use dagnet_server::groups::models::RunStatus;
use dagnet_server::runs::constants::NODES_PER_STATEMENT;
use dagnet_server::runs::constants::RUN_CLAIMED_EVENT;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// The scheduler's events the listing describes `runs` from, in one read per chunk: the terminal event of each that ended without succeeding, each group member's claim, the version skips each group run's members recorded, and the signals that stopped the worker of each asked to cancel; a payload this release can't decode is left out.
pub(crate) async fn scheduler_events<R: RunRecordFields>(
    mut transaction: ControlTransaction,
    runs: &[R],
) -> Result<(ControlTransaction, Vec<SchedulerEvent>), ControlError> {
    let invocations: Vec<String> = runs
        .iter()
        .filter(|run| {
            run.parent_run_id().is_some()
                || run.kind() == RunKind::JobGroup
                || run.cancel_requested()
                || matches!(
                    run.status(),
                    RunStatus::Failed | RunStatus::Cancelled | RunStatus::Skipped
                )
        })
        .map(|run| format!("scheduler/{}", run.run_id()))
        .collect::<BTreeSet<String>>()
        .into_iter()
        .collect();
    let mut events: Vec<SchedulerEvent> = Vec::new();
    for chunk in invocations.chunks(NODES_PER_STATEMENT) {
        let rows;
        (transaction, rows) = query(
            transaction,
            &format!(
                "SELECT event_type, run_id, payload FROM recall_events \
                 WHERE event_type IN ($1, $2, $3, $4) AND invocation_id IN ({})",
                Parameter::placeholders(5..=chunk.len() + 4)
            ),
            [
                RUN_TERMINATED_EVENT,
                RUN_CLAIMED_EVENT,
                VERSION_SKIPPED_EVENT_TYPE,
                WORKER_SIGNALLED_EVENT,
            ]
            .into_iter()
            .map(|event| Parameter::Text(event.into()))
            .chain(chunk.iter().cloned().map(Parameter::Text))
            .collect(),
        )
        .await?;
        for row in rows {
            let run_id: Uuid = serde_json::from_value(row["run_id"].clone())
                .map_err(|error| ControlError::Schema(format!("stored run ID: {error}")))?;
            let payload: serde_json::Value = match &row["payload"] {
                serde_json::Value::String(text) => {
                    let Ok(payload) = serde_json::from_str(text) else {
                        continue;
                    };
                    payload
                }
                other => other.clone(),
            };
            let event_type = row["event_type"].as_str().unwrap_or_default().to_owned();
            events.push((event_type, run_id, payload));
        }
    }
    Ok((transaction, events))
}

/// Set `reason_code` on each run that ended without succeeding, and the help its worker sent on the failure `failure_causes` set, from its terminal event among `events`; one this release can't read leaves that run without either, so it never fails the listing. A blocked member's worker reported it failed, but the server holds it as held back by another member, so it reads that way.
pub(crate) fn reason_codes<Q, R>(runs: &mut [R], events: &[SchedulerEvent])
where
    Q: ChangeRequestFields + serde::de::DeserializeOwned,
    R: RunRecordFields,
{
    let mut found: BTreeMap<Uuid, (Option<RunReasonCode>, Option<String>)> = BTreeMap::new();
    for (_, _, payload) in events
        .iter()
        .filter(|(event_type, _, _)| event_type == RUN_TERMINATED_EVENT)
    {
        let Ok(request) = serde_json::from_value::<Q>(payload["change"].clone()) else {
            continue;
        };
        if let ChangeView::Finished {
            reason_code, help, ..
        } = request.change().view()
        {
            found.insert(request.run_id(), (reason_code, help.map(str::to_owned)));
        }
    }
    for run in runs.iter_mut() {
        let status: RunStatus = run.status();
        let (reason_code, help) = found
            .remove(&run.run_id())
            .filter(|_| {
                matches!(
                    status,
                    RunStatus::Failed | RunStatus::Cancelled | RunStatus::Skipped
                )
            })
            .unwrap_or_default();
        let reason_code = if status == RunStatus::Blocked {
            Some(RunReasonCode::UpstreamNotSucceeded)
        } else {
            reason_code
        };
        run.set_reason(reason_code, help);
    }
}
