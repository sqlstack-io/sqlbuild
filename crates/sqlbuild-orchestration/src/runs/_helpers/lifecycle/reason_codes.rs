//! Why each run that didn't succeed ended, read from its terminal event rather than stored again.

use std::collections::BTreeMap;

use uuid::Uuid;

use crate::runs::constants::{NODES_PER_STATEMENT, RUN_TERMINATED_EVENT};
use crate::runs::models::{RunChange, RunChangeRequest, RunReasonCode, RunRecord, RunStatus};
use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::models::{ControlTransaction, Parameter};

/// Set `reason_code` on each run that ended without succeeding, and the help its worker sent on the failure `failure_causes` set; a terminal event this release can't read leaves that run without either, so it never fails the listing. A blocked member's worker reported it failed, but the server holds it as held back by another member, so it reads that way.
pub(crate) async fn reason_codes(
    mut transaction: ControlTransaction,
    runs: &mut [RunRecord],
) -> Result<ControlTransaction, ControlError> {
    let ended: Vec<String> = runs
        .iter()
        .filter(|run| {
            matches!(
                run.status,
                RunStatus::Failed | RunStatus::Cancelled | RunStatus::Skipped
            )
        })
        .map(|run| format!("scheduler/{}", run.run_id))
        .collect();
    let mut found: BTreeMap<Uuid, (Option<RunReasonCode>, Option<String>)> = BTreeMap::new();
    for chunk in ended.chunks(NODES_PER_STATEMENT) {
        let rows;
        (transaction, rows) = query(
            transaction,
            &format!(
                "SELECT payload FROM recall_events WHERE event_type=$1 AND invocation_id IN ({})",
                Parameter::placeholders(2..=chunk.len() + 1)
            ),
            std::iter::once(Parameter::Text(RUN_TERMINATED_EVENT.into()))
                .chain(chunk.iter().cloned().map(Parameter::Text))
                .collect(),
        )
        .await?;
        for row in rows {
            let payload: serde_json::Value = match &row["payload"] {
                serde_json::Value::String(text) => {
                    let Ok(payload) = serde_json::from_str(text) else {
                        continue;
                    };
                    payload
                }
                other => other.clone(),
            };
            let Ok(request) = serde_json::from_value::<RunChangeRequest>(payload["change"].clone())
            else {
                continue;
            };
            if let RunChange::Finished {
                reason_code, help, ..
            } = request.change
            {
                found.insert(request.run_id, (reason_code, help));
            }
        }
    }
    for run in runs.iter_mut() {
        let (reason_code, help) = found.remove(&run.run_id).unwrap_or_default();
        run.reason_code = if run.status == RunStatus::Blocked {
            Some(RunReasonCode::UpstreamNotSucceeded)
        } else {
            reason_code
        };
        if let Some(failure) = run.failure.as_mut() {
            failure.help = help;
        }
    }
    Ok(transaction)
}
