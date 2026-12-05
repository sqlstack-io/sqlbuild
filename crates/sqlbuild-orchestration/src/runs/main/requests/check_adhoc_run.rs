//! A dry run resolves and decides a command exactly as a launch would, but queues and audits nothing.

use std::collections::BTreeSet;

use uuid::Uuid;

use crate::credentials::models::{Action, AuditContext};
use crate::runs::_helpers::lifecycle::publications::current_publication;
use crate::runs::_helpers::requests::adhoc::{frozen_ungrouped_request, permission_decisions};
use crate::runs::constants::{CLONE_CHECK_NOTE, JANITOR_CHECK_NOTE};
use crate::runs::models::{AdhocCheck, AdhocCheckRequest, FrozenAdhoc, RunCommand};
use crate::runs::types::CommandPlanner;
use crate::snapshots::main::write_sets::holds_on_nodes::holds_on_nodes;
use crate::store::errors::ControlError;
use crate::store::main::{begin::begin, commit::commit};
use crate::store::models::{ControlStore, ControlTransaction, TransactionMode};

/// Without view on every current node the dry run reveals nothing, and it never records a denial; a build of one job group is refused as its launch is.
pub async fn check_adhoc_run(
    store: &ControlStore,
    (context, principal_id): (&AuditContext, Uuid),
    planner: &dyn CommandPlanner,
    request: &AdhocCheckRequest,
) -> Result<AdhocCheck, ControlError> {
    let transaction = begin(store, TransactionMode::Read).await?;
    let (transaction, current) =
        current_publication(transaction, planner, (request.location_id, &request.target)).await?;
    let nodes: BTreeSet<String> = current
        .as_ref()
        .map(|(_, publication)| publication.node_keys.clone())
        .unwrap_or_default();
    let (transaction, viewing) = holds_on_nodes(
        transaction,
        principal_id,
        (Action::View, request.location_id, &request.target),
        nodes,
    )
    .await?;
    let (transaction, frozen) = match current {
        Some((snapshot, publication)) if viewing => {
            let (transaction, frozen) = frozen_ungrouped_request(
                transaction,
                context,
                (snapshot.snapshot_id, &publication),
                (request, Uuid::nil()),
            )
            .await?;
            (transaction, frozen)
        }
        None if viewing => (
            transaction,
            Err("this target has no publication yet".to_owned()),
        ),
        _ => (
            transaction,
            Err("view on every node of this target is required".to_owned()),
        ),
    };
    let FrozenAdhoc {
        verb,
        request: frozen,
        fit,
        still_running,
    } = match frozen {
        Ok(frozen) => frozen,
        Err(refusal) => {
            commit(transaction).await?;
            return Ok(AdhocCheck {
                snapshot_id: None,
                verb: None,
                selection: Vec::new(),
                write_set: Vec::new(),
                settings: Default::default(),
                permissions: Vec::new(),
                error: Some(refusal),
                launchable: false,
                still_running: Vec::new(),
                note: None,
            });
        }
    };
    let note: Option<String> = match frozen.command {
        RunCommand::Clone => Some(CLONE_CHECK_NOTE.to_owned()),
        RunCommand::Janitor => Some(JANITOR_CHECK_NOTE.to_owned()),
        _ => None,
    };
    let (transaction, permissions) =
        permission_decisions(transaction, principal_id, (&frozen, &fit)).await?;
    commit(transaction).await?;
    Ok(AdhocCheck {
        snapshot_id: Some(frozen.snapshot_id),
        launchable: permissions.iter().all(|permission| permission.allowed),
        verb: Some(verb),
        selection: frozen.selection.into_iter().collect(),
        write_set: frozen.write_set.into_iter().collect(),
        settings: frozen.settings,
        permissions,
        error: None,
        still_running,
        note,
    })
}
