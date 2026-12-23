//! Manual job freezing, idempotence, authorization and publication share one transaction.

use serde_json::json;
use uuid::Uuid;

use crate::authorization::main::decisions::refuse_unknown::refuse_unknown;
use crate::authorization::models::Action;
use crate::authorization::types::PermissionScope;
use crate::run_core::runs::models::RunKind;
use crate::runs::_helpers::requests::permissions::authorize_execution;
use crate::runs::_helpers::requests::publication::publish_request;
use crate::runs::constants::{MANUAL_JOB_AUDIT_TAG, UNUSED_WINDOW_HELP};
use crate::runs::main::requests::frozen_job_request::frozen_job_request;
use crate::runs::models::{JobRunRequest, RunRequest, RunWindow};
use crate::runs::types::CommandPlanner;
use crate::snapshots::main::reads::read_snapshot_nodes::read_snapshot_nodes;
use crate::snapshots::models::SnapshotNode;
use dagnet_auth::access::main::decisions::authorize_person::authorize_person;
use dagnet_auth::credentials::main::audit::append_audit::append_audit;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::access::main::authorize_listing::authorize_listing;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::runs::main::history::record_authored::record_authored;
use dagnet_server::runs::main::history::refuse_derived_run_id::refuse_derived_run_id;
use dagnet_server::runs::main::history::request_retry::request_retry;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// Narrowing resolves selectors over the whole publication, so a person needs view on every node to narrow.
pub(crate) async fn request_job_run_in(
    mut transaction: ControlTransaction,
    (context, credentials): (&AuditContext, Option<Uuid>),
    (planner, request): (Option<&dyn CommandPlanner>, &JobRunRequest),
) -> Result<(ControlTransaction, bool), ControlError> {
    refuse_derived_run_id(request.run_id)?;
    let mut context = context.clone();
    let scope = PermissionScope {
        action: Action::JobRun,
        location_id: Some(request.location_id),
        target: Some(request.target.clone()),
        nodes: Default::default(),
    };
    if let Some(credentials) = credentials {
        (transaction, context) = authorize_person(
            transaction,
            (&context, credentials),
            &scope,
            DefaultRole::None,
        )
        .await?;
        if !request.select.is_empty() || !request.exclude.is_empty() {
            (transaction, _) = authorize_listing::<crate::authorization::models::Action>(
                transaction,
                (&context, credentials),
                (request.location_id, &request.target),
                DefaultRole::None,
            )
            .await?;
        }
    }
    if context.actor.trim().is_empty()
        || context.granting_role.trim().is_empty()
        || request.target.trim().is_empty()
        || request.job_key.trim().is_empty()
        || request.reason.trim().is_empty()
    {
        return Err(ControlError::Invalid(
            "job run needs an actor, granting role, target, job and reason".into(),
        ));
    }
    if request.window.as_ref().is_some_and(|window| match window {
        RunWindow::Timestamp { start, end } => start >= end,
        RunWindow::Integer { start, end } => start > end,
    }) {
        return Err(ControlError::Invalid(
            "backfill window start must not follow end, and must come before a timestamp end"
                .into(),
        ));
    }
    if request.full_refresh && request.window.is_some() {
        return Err(ControlError::Invalid(
            "a backfill window and a full refresh cannot be combined".into(),
        ));
    }
    let event_id = Uuid::new_v5(&request.run_id, MANUAL_JOB_AUDIT_TAG);
    let (transaction, retry) =
        request_retry(transaction, &context, (request.run_id, &json!(request))).await?;
    if retry {
        return Ok((transaction, false));
    }
    let transaction = match credentials {
        Some(credentials) => known_job(transaction, (&context, credentials), request).await?,
        None => transaction,
    };
    let (mut transaction, frozen) =
        frozen_job_request(transaction, (&context, planner), request).await?;
    if let Some(credentials) = credentials {
        (transaction, context) = authorize_execution(
            transaction,
            (&context, credentials),
            (&frozen, Action::JobRun),
        )
        .await?;
    }
    let transaction = refuse_unused_window(transaction, &frozen).await?;
    let (transaction, _) = publish_request(transaction, &frozen).await?;
    let transaction =
        record_authored(transaction, &context, (request.run_id, &json!(request))).await?;
    let transaction = append_audit(transaction, &context, (event_id, "job.run_requested"),
        (json!({"location_id":request.location_id,"target":request.target,"job_key":request.job_key,"run_id":request.run_id}),
         json!(null), json!({"request":request,"frozen":frozen}))).await?;
    Ok((transaction, true))
}

/// Refuses a group backfill whose members build no node its window bounds: a model with a cursor, a source its loader loads by cursor_column, or a Python asset or check, which can read the window at run time. A group run never plans, so each member would build in full. A group selecting nothing is left alone, as a plan of no nodes is, and so is one with a loader no source declares, whose cursor column its published definition doesn't hold. Runs only once the person may run every node, so a refusal tells nothing about nodes they can't see.
async fn refuse_unused_window(
    transaction: ControlTransaction,
    frozen: &RunRequest,
) -> Result<ControlTransaction, ControlError> {
    if frozen.kind != RunKind::JobGroup || frozen.window.is_none() || frozen.selection.is_empty() {
        return Ok(transaction);
    }
    let (transaction, nodes) =
        read_snapshot_nodes(transaction, frozen.snapshot_id, &frozen.selection).await?;
    let set = |node: &SnapshotNode, pointer: &str| {
        node.definition
            .pointer(pointer)
            .is_some_and(|value| !value.is_null())
    };
    let windowed = |node: &SnapshotNode| match node.kind.as_str() {
        "model" => set(node, "/config/cursor"),
        "asset" | "check" => true,
        "source" => {
            set(node, "/entry/loader")
                && (set(node, "/entry/cursor_column") || set(node, "/intermediate_loader"))
        }
        _ => false,
    };
    if nodes.values().any(windowed) {
        return Ok(transaction);
    }
    Err(ControlError::Invalid(format!(
        "no node job group {} selects uses a cursor, so its backfill window would be ignored; \
         {UNUSED_WINDOW_HELP}",
        frozen.job_key.as_deref().unwrap_or_default()
    )))
}

/// A person's unknown job is refused like a forbidden one unless they may run every node of the target.
async fn known_job(
    transaction: ControlTransaction,
    credentials: (&AuditContext, Uuid),
    request: &JobRunRequest,
) -> Result<ControlTransaction, ControlError> {
    let (transaction, jobs) = query(transaction,
        "SELECT j.job_key FROM {prefix}jobs j JOIN {prefix}current_snapshots c ON c.location_id=j.location_id \
         AND c.target=j.target AND c.snapshot_id=j.snapshot_id WHERE j.location_id=$1 AND j.target=$2 AND j.job_key=$3",
        vec![Parameter::Id(request.location_id), Parameter::Text(request.target.clone()), Parameter::Text(request.job_key.clone())]).await?;
    if jobs.is_empty() {
        return refuse_unknown(
            transaction,
            credentials,
            (Action::JobRun, Some((request.location_id, &request.target))),
            ControlError::Invalid("published job not found in this location and target".into()),
        )
        .await;
    }
    Ok(transaction)
}
