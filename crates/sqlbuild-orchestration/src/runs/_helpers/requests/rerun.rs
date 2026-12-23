//! Retry immutable execution inputs, narrowing only to durable unfinished outcomes or to named nodes of the source run.

use std::collections::BTreeSet;

use serde_json::from_value;
use uuid::Uuid;

use crate::authorization::models::Action;
use crate::authorization::types::PermissionScope;
use crate::declarations::main::definitions::frozen_definitions::frozen_definitions;
use crate::runs::_helpers::lifecycle::pinned_jobs::{build_settings, narrow_pinned_jobs};
use crate::runs::_helpers::requests::permissions::authorize_execution;
use dagnet_server::runs::constants::{RETRY_ACTOR, UNFINISHED_NODE_STATUSES};

use crate::run_core::runs::models::{RunKind, RunOrigin};
use crate::runs::models::{RunCommand, RunRequest};
use crate::snapshots::constants::SOURCE_KEY_PREFIX;
use crate::snapshots::main::write_sets::job_write_set::job_write_set;
use crate::snapshots::main::write_sets::needed_functions::needed_functions;
use dagnet_auth::access::main::decisions::authorize_person::authorize_person;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::access::main::authorize_listing::authorize_listing;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::groups::models::RunStatus;
use dagnet_server::runs::models::RerunRequest;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

pub(crate) async fn frozen_rerun(
    transaction: ControlTransaction,
    credentials: (&AuditContext, Option<Uuid>),
    request: &RerunRequest,
) -> Result<(ControlTransaction, (AuditContext, RunRequest)), ControlError> {
    freeze(transaction, credentials, (request, false)).await
}

/// An automatic retry of `nodes` of a source run, which may still be under way: they are its failures and what they block.
pub(crate) async fn frozen_retry(
    transaction: ControlTransaction,
    (source_run_id, retry_id): (Uuid, Uuid),
    (nodes, reason): (&BTreeSet<String>, String),
) -> Result<(ControlTransaction, RunRequest), ControlError> {
    let context = AuditContext {
        actor: RETRY_ACTOR.into(),
        granting_role: "system:scheduler".into(),
        request_id: retry_id,
        ip_address: None,
    };
    let (transaction, rows) = query(
        transaction,
        "SELECT priority FROM {prefix}runs WHERE run_id=$1",
        vec![Parameter::Id(source_run_id)],
    )
    .await?;
    let request = RerunRequest {
        run_id: retry_id,
        source_run_id,
        from_failure: false,
        reason,
        priority: rows
            .first()
            .and_then(|row| row["priority"].as_i64())
            .unwrap_or_default(),
        nodes: nodes.iter().cloned().collect(),
    };
    let (transaction, (_, frozen)) =
        freeze(transaction, (&context, None), (&request, true)).await?;
    Ok((transaction, frozen))
}

/// The source run's request as its rerun: whole, of named nodes, or from failure. A rerun of named nodes or from failure leaves out the failed audits a group run reran alone in its members, which neither names.
async fn freeze(
    transaction: ControlTransaction,
    (context, credentials): (&AuditContext, Option<Uuid>),
    (request, under_way): (&RerunRequest, bool),
) -> Result<(ControlTransaction, (AuditContext, RunRequest)), ControlError> {
    let (mut transaction, rows) = query(
        transaction,
        "SELECT request_json, status FROM {prefix}runs WHERE run_id=$1",
        vec![Parameter::Id(request.source_run_id)],
    )
    .await?;
    let Some(source) = rows.first() else {
        if let Some(credentials) = credentials {
            authorize_person(
                transaction,
                (context, credentials),
                &PermissionScope::action(Action::RunRerun, None),
                DefaultRole::None,
            )
            .await?;
        }
        return Err(ControlError::Invalid("source run was not found".into()));
    };
    let status: RunStatus = from_value(source["status"].clone())
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    let mut frozen: RunRequest = from_value(source["request_json"].clone())
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    let named: BTreeSet<&str> = request.nodes.iter().map(String::as_str).collect();
    if !named.is_empty() {
        if request.from_failure {
            return Err(ControlError::Invalid(
                "rerun either named nodes or from failure".into(),
            ));
        }
        if let Some(credentials) = credentials {
            (transaction, _) = authorize_listing::<crate::authorization::models::Action>(
                transaction,
                (context, credentials),
                (frozen.location_id, &frozen.target),
                DefaultRole::None,
            )
            .await?;
        }
        frozen.selection.retain(|key| named.contains(key.as_str()));
    }
    if request.from_failure {
        let rows;
        (transaction, rows) = query(
            transaction,
            &format!(
                "SELECT node_key FROM {{prefix}}run_nodes WHERE run_id=$1 AND kind='node' AND status IN ({UNFINISHED_NODE_STATUSES})"
            ),
            vec![Parameter::Id(request.source_run_id)],
        )
        .await?;
        let failed: BTreeSet<_> = rows
            .iter()
            .filter_map(|row| row["node_key"].as_str())
            .collect();
        frozen.selection.retain(|key| failed.contains(key.as_str()));
    }
    if !named.is_empty() || request.from_failure {
        frozen.member_audits.clear();
    }
    let narrowed: usize = frozen.selection.len();
    (transaction, (frozen.selection, frozen.write_set)) =
        rerun_scope(transaction, &frozen, &frozen.selection).await?;
    narrow_pinned_jobs(&mut frozen);
    frozen.chain_run_id = Some(frozen.chain_run_id.unwrap_or(request.source_run_id));
    frozen.run_id = request.run_id;
    frozen.origin = RunOrigin::Rerun;
    frozen.parent_run_id = None;
    frozen.root_run_id = request.run_id;
    frozen.trigger_id = None;
    frozen.tick_id = None;
    frozen.rerun_of_run_id = Some(request.source_run_id);
    frozen.retry = None;
    frozen.requested_by = context.actor.clone();
    frozen.priority = request.priority;
    let mut context = context.clone();
    if let Some(credentials) = credentials {
        (transaction, context) = authorize_execution(
            transaction,
            (&context, credentials),
            (&frozen, Action::RunRerun),
        )
        .await?;
        frozen.requested_by.clone_from(&context.actor);
    }
    if !status.is_terminal() && !under_way {
        return Err(ControlError::Invalid(
            "rerun requires a terminal source run".into(),
        ));
    }
    if request.from_failure && frozen.selection.is_empty() {
        return Err(ControlError::Invalid(
            "source run has no failed, cancelled, skipped or unreached nodes".into(),
        ));
    }
    if narrowed != named.len() && !named.is_empty() {
        return Err(ControlError::Invalid(
            "rerun nodes must be in the source run's selection".into(),
        ));
    }
    Ok((transaction, (context, frozen)))
}

/// What a rerun of `selection` builds and writes; a janitor rerun claims its source's whole target again. `selection`, for a build with the functions its nodes call that the source run writes, or for a group the functions its pinned members select, which a build of them plans, and the source run's writers among them and, for a build, every source they load.
pub(crate) async fn rerun_scope(
    transaction: ControlTransaction,
    source: &RunRequest,
    selection: &BTreeSet<String>,
) -> Result<(ControlTransaction, (BTreeSet<String>, BTreeSet<String>)), ControlError> {
    if source.command == RunCommand::Janitor {
        return Ok((transaction, (selection.clone(), source.write_set.clone())));
    }
    let (transaction, allowed) = rerun_allowed(transaction, source).await?;
    let (transaction, selection) = if source.command == RunCommand::Build {
        needed_functions(transaction, source.snapshot_id, (selection, &allowed)).await?
    } else {
        (transaction, selection.clone())
    };
    let settings = build_settings((&source.settings, &source.job_settings));
    let (transaction, writers) =
        job_write_set(transaction, source.snapshot_id, (&selection, &settings)).await?;
    let mut write_set: BTreeSet<String> = source
        .write_set
        .iter()
        .filter(|key| writers.contains(*key))
        .cloned()
        .collect();
    if source.command == RunCommand::Build && source.kind != RunKind::JobGroup {
        write_set.extend(
            writers
                .into_iter()
                .filter(|key| key.starts_with(SOURCE_KEY_PREFIX)),
        );
    }
    Ok((transaction, (selection, write_set)))
}

/// The nodes a rerun of `source` may add: its write set, or for a group, whose write set is empty and whose selection a rerun narrows, the selection the group pins in its snapshot.
async fn rerun_allowed(
    transaction: ControlTransaction,
    source: &RunRequest,
) -> Result<(ControlTransaction, BTreeSet<String>), ControlError> {
    if source.kind != RunKind::JobGroup {
        return Ok((transaction, source.write_set.clone()));
    }
    let (transaction, mut frozen) = frozen_definitions(transaction, [source.snapshot_id]).await?;
    let definitions = frozen.take(source.snapshot_id)?;
    let group = source
        .group_declaration(&definitions)
        .ok_or_else(|| ControlError::Invalid("group is absent from the pinned snapshot".into()))?;
    Ok((transaction, group.job.selection.clone()))
}
