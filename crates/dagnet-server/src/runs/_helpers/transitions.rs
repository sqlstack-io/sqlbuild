use crate::groups::models::RunStatus;
use crate::runs::models::{ChangingRun, RunEvent, Transition};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use dagnet_store::store::types::Row;
/// A launch-response observation is append-only even after completion, but requires recorded ownership.
pub(crate) async fn check_launch_claim(
    transaction: ControlTransaction,
    request: &RunEvent<'_>,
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
    request: &RunEvent<'_>,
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

pub(crate) fn validate_change(
    state: &ChangingRun,
    request: &RunEvent<'_>,
) -> Result<(), ControlError> {
    use RunStatus::{Launched, Queued, Running, Unresponsive};
    if !matches!(state.status, Queued | Launched | Running | Unresponsive) {
        return Err(ControlError::Invalid("terminal runs cannot change".into()));
    }
    if !matches!(request.transition, Transition::Cancel { .. })
        && request.claim_id != state.worker_instance
    {
        return Err(ControlError::Invalid(
            "run change does not belong to the current claim".into(),
        ));
    }
    if matches!(request.transition, Transition::Cancel { forced: true, .. })
        && state.cancel_requested_at.is_none()
    {
        return Err(ControlError::Invalid(
            "only a run being cancelled can be forced; cancel it first".into(),
        ));
    }
    let valid = match request.transition {
        Transition::LaunchFailed | Transition::Invalid => false,
        Transition::Claimed => state.worker_instance.is_some(),
        Transition::Starting => {
            state.worker_instance.is_some() && matches!(state.status, Queued | Launched)
        }
        Transition::Progress => matches!(state.status, Running | Unresponsive),
        Transition::WorkerLost(worker_id) => {
            matches!(state.status, Running | Unresponsive)
                && state.worker_instance == Some(worker_id)
        }
        Transition::Unresponsive => state.status == Running,
        Transition::Recovered => state.status == Unresponsive,
        Transition::Cancel { forced, .. } => forced || state.cancel_requested_at.is_none(),
        Transition::Finish { requires_worker } => {
            state.worker_instance.is_some() || !requires_worker
        }
    };
    if !valid {
        return Err(ControlError::Invalid(
            "run change is inconsistent with the current lifecycle".into(),
        ));
    }
    Ok(())
}

use dagnet_store::store::main::decode_row::decode_row;
pub(crate) async fn locked_run(
    transaction: ControlTransaction,
    run_id: uuid::Uuid,
) -> Result<(ControlTransaction, ChangingRun), ControlError> {
    let lock = match transaction.store {
        dagnet_store::store::models::ControlStore::Postgres(_) => " FOR UPDATE",
        dagnet_store::store::models::ControlStore::Sqlite(_) => "",
    };
    let (transaction, rows) = query(
        transaction,
        &format!("SELECT r.status, r.cancel_requested_at, r.node_counts_json, r.worker_instance FROM {{prefix}}runs r WHERE r.run_id=$1{lock}"),
        vec![Parameter::Id(run_id)],
    )
    .await?;
    let state: ChangingRun = decode_row(
        rows.into_iter()
            .next()
            .ok_or_else(|| ControlError::Invalid("run does not exist".into()))?,
    )?;
    Ok((transaction, state))
}
