//! A person confirms a lost run's warehouse statements stopped, which clears every node it still blocks, recorded on the run and in the audit log.

use serde_json::json;
use uuid::Uuid;

use crate::authorization::main::decisions::authorize_person::authorize_person;
use crate::credentials::main::audit::append_audit::append_audit;
use crate::credentials::models::{Action, AuditContext, DefaultRole, PermissionScope};
use crate::runs::_helpers::lifecycle::claims::claim_id;
use crate::runs::_helpers::lifecycle::events::append_run_event;
use crate::runs::_helpers::lifecycle::takeovers::{blocked_nodes, recorded};
use crate::runs::_helpers::requests::permissions::authorize_execution;
use crate::runs::constants::{STATEMENTS_CONFIRMED_STOPPED_KEY, UNREPORTED_END_KEYS};
use crate::runs::models::{
    ConfirmStoppedRequest, ConfirmedStopped, RunChange, RunChangeRequest, RunRequest,
};
use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::models::{ControlTransaction, Parameter};

/// A person's confirmation, authorized as cancelling run `run_id`: refused unless the scheduler ended it as lost and it still blocks a node. A replay returns the nodes the first confirmation cleared.
pub(crate) async fn confirm_stopped_in(
    transaction: ControlTransaction,
    credentials: (&AuditContext, Uuid),
    (run_id, request): (Uuid, &ConfirmStoppedRequest),
) -> Result<(ControlTransaction, ConfirmedStopped), ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT request_json, location_id, target FROM sqb_runs WHERE run_id=$1",
        vec![Parameter::Id(run_id)],
    )
    .await?;
    let Some(row) = rows.into_iter().next() else {
        authorize_person(
            transaction,
            credentials,
            &PermissionScope::action(Action::RunCancel, None),
            DefaultRole::None,
        )
        .await?;
        return Err(ControlError::Invalid("run does not exist".into()));
    };
    let frozen: RunRequest = serde_json::from_value(row["request_json"].clone())
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    let (transaction, context) =
        authorize_execution(transaction, credentials, (&frozen, Action::RunCancel)).await?;
    confirm_stopped_by(transaction, &context, (run_id, request)).await
}

/// `context`'s confirmation, already authorized, that run `run_id`'s statements stopped; the control-store owner's needs no person check.
pub(crate) async fn confirm_stopped_by(
    transaction: ControlTransaction,
    context: &AuditContext,
    (run_id, request): (Uuid, &ConfirmStoppedRequest),
) -> Result<(ControlTransaction, ConfirmedStopped), ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT request_json, location_id, target FROM sqb_runs WHERE run_id=$1",
        vec![Parameter::Id(run_id)],
    )
    .await?;
    let Some(row) = rows.into_iter().next() else {
        return Err(ControlError::Invalid("run does not exist".into()));
    };
    let target: String = row["target"].as_str().unwrap_or_default().to_owned();
    if request.reason.trim().is_empty() {
        return Err(ControlError::Invalid(
            "confirming a run's statements stopped needs a reason".into(),
        ));
    }
    let event_id = Uuid::new_v5(
        &claim_id(run_id),
        STATEMENTS_CONFIRMED_STOPPED_KEY.as_bytes(),
    );
    let (transaction, previous) = query(
        transaction,
        "SELECT payload FROM recall_events WHERE event_id=$1",
        vec![Parameter::Text(event_id.to_string())],
    )
    .await?;
    if let Some(previous) = previous.first() {
        let node_keys = match RunChange::stored(&previous["payload"])? {
            Some(RunChange::StatementsConfirmedStopped { node_keys, .. }) => node_keys,
            _ => Default::default(),
        };
        return Ok((
            transaction,
            ConfirmedStopped {
                applied: false,
                node_keys,
            },
        ));
    }
    let (transaction, ended) =
        recorded(transaction, std::iter::once(run_id), &UNREPORTED_END_KEYS).await?;
    if ended.is_empty() {
        return Err(ControlError::Invalid(format!(
            "run {run_id} wasn't lost: only a run the server ended after losing its worker blocks nodes"
        )));
    }
    let (transaction, node_keys) = blocked_nodes(transaction, (run_id, &target)).await?;
    if node_keys.is_empty() {
        return Err(ControlError::Invalid(format!(
            "run {run_id} no longer blocks any node: later runs have started every node it left running"
        )));
    }
    let change = RunChangeRequest {
        event_id,
        run_id,
        claim_id: None,
        change: RunChange::StatementsConfirmedStopped {
            actor: context.actor.clone(),
            from: request.from,
            reason: request.reason.clone(),
            node_keys: node_keys.clone(),
        },
    };
    let (transaction, _) = append_run_event(
        transaction,
        (run_id, event_id),
        change.change.event_type(),
        json!({ "change": change }),
    )
    .await?;
    let transaction = append_audit(
        transaction,
        context,
        (event_id, "run.statements_confirmed_stopped"),
        (
            json!({"location_id": row["location_id"], "target": row["target"], "run_id": run_id}),
            json!({"blocked_nodes": node_keys}),
            json!({"blocked_nodes": [], "from": request.from, "reason": request.reason}),
        ),
    )
    .await?;
    Ok((
        transaction,
        ConfirmedStopped {
            applied: true,
            node_keys,
        },
    ))
}
