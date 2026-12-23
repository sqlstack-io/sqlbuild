//! A person, or the control-store owner, confirms a lost run's warehouse statements stopped, which clears every node it still blocks, recorded on the run and in the audit log.

use crate::run_core::runs::types::RunChangeKind;
use serde_json::json;
use uuid::Uuid;

use crate::run_core::lost_runs::models::{ConfirmStoppedRequest, ConfirmedStopped};
use crate::run_core::runs::_helpers::lifecycle::events::append_run_event;
use crate::run_core::runs::_helpers::lifecycle::takeovers::{blocked_nodes, recorded};
use crate::run_core::runs::constants::STATEMENTS_CONFIRMED_STOPPED_KEY;
use crate::run_core::runs::models::ChangeView;
use crate::run_core::runs::types::{ChangeRequestFields, RunHost};
use dagnet_auth::credentials::main::audit::append_audit::append_audit;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::runs::main::claims::claim_id::claim_id;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// A confirmation that run `run_id`'s statements stopped: a person's is authorized as cancelling the run, and omitting the person is only for trusted callers that own the control store. Refused unless the scheduler ended the run as lost and it still blocks a node. A replay returns the nodes the first confirmation cleared.
pub(crate) async fn confirm_stopped_in<H: RunHost>(
    transaction: ControlTransaction,
    (context, credentials): (&AuditContext, Option<Uuid>),
    (run_id, request): (Uuid, &ConfirmStoppedRequest),
) -> Result<(ControlTransaction, ConfirmedStopped), ControlError> {
    let (transaction, context) = match credentials {
        Some(principal) => {
            H::authorize_run_cancel(transaction, (context, principal), run_id).await?
        }
        None => (transaction, context.clone()),
    };
    let context = &context;
    let (transaction, rows) = query(
        transaction,
        "SELECT request_json, location_id, target FROM {prefix}runs WHERE run_id=$1",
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
        let stored = H::Change::stored(&previous["payload"])?;
        let node_keys = match stored.as_ref().map(RunChangeKind::view) {
            Some(ChangeView::StatementsConfirmedStopped { node_keys }) => node_keys.clone(),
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
    let change = H::ChangeRequest::server_change(
        event_id,
        (run_id, None),
        H::Change::statements_confirmed_stopped(
            context.actor.clone(),
            request.from,
            request.reason.clone(),
            node_keys.clone(),
        ),
    );
    let (transaction, _) = append_run_event::<H>(
        transaction,
        (run_id, event_id),
        change.change().event_type(),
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

use dagnet_server::launchers::constants::UNREPORTED_END_KEYS;
