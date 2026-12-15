//! A dry run resolves and decides a command exactly as a launch would, but queues and audits nothing.

use std::collections::BTreeSet;

use uuid::Uuid;

use crate::adhoc_groups::models::FrozenGroup;
use crate::credentials::models::{Action, AuditContext};
use crate::runs::_helpers::lifecycle::publications::current_publication;
use crate::runs::_helpers::lifecycle::withheld_vars::{reads_variable_values, shown_variables};
use crate::runs::_helpers::requests::adhoc::{group_refusal, named_members, permission_decisions};
use crate::runs::_helpers::requests::group_plan::frozen_command;
use crate::runs::constants::CLONE_CHECK_NOTE;
use crate::runs::models::{
    AdhocCheck, AdhocCheckRequest, AdhocPermission, FrozenAdhoc, RerunFit, RunCommand, RunRequest,
};
use crate::runs::types::{CommandPlanner, FrozenJobGroup};
use crate::snapshots::main::write_sets::holds_on_nodes::holds_on_nodes;
use crate::store::errors::ControlError;
use crate::store::main::{begin::begin, commit::commit};
use crate::store::models::{ControlStore, ControlTransaction, TransactionMode};

/// Without view on every current node the dry run reveals nothing, and it never records a denial; a build naming one group is frozen member by member, as its plan is, and its launch refused.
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
            let (transaction, frozen) = frozen_command(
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
    let (
        FrozenAdhoc {
            verb,
            request: frozen,
            fit,
            still_running,
        },
        group,
    ) = match frozen {
        Ok(frozen) => frozen,
        Err(refusal) => {
            commit(transaction).await?;
            return Ok(AdhocCheck {
                snapshot_id: None,
                verb: None,
                selection: Vec::new(),
                write_set: Vec::new(),
                settings: Default::default(),
                variables: Vec::new(),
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
        _ => None,
    };
    let (transaction, permissions) =
        decided_permissions(transaction, principal_id, (&frozen, &group, &fit)).await?;
    let (transaction, values) = reads_variable_values(
        transaction,
        principal_id,
        (request.location_id, &request.target),
    )
    .await?;
    commit(transaction).await?;
    let mut settings = frozen.settings;
    let variables = shown_variables(&mut settings, values);
    Ok(AdhocCheck {
        snapshot_id: Some(frozen.snapshot_id),
        launchable: permissions.iter().all(|permission| permission.allowed),
        verb: Some(verb),
        selection: frozen.selection.into_iter().collect(),
        write_set: frozen.write_set.into_iter().collect(),
        settings,
        variables,
        permissions,
        error: None,
        still_running,
        note,
    })
}

/// The permissions launching `frozen` needs, a build naming jobs with no group's with those each job's own build needs; for a declared group, the launching action is refused with the launch's own refusal and the rest decided per member's own request.
async fn decided_permissions(
    transaction: ControlTransaction,
    principal_id: Uuid,
    (frozen, group, fit): (&RunRequest, &FrozenJobGroup, &RerunFit),
) -> Result<(ControlTransaction, Vec<AdhocPermission>), ControlError> {
    let (mut transaction, mut permissions) =
        permission_decisions(transaction, principal_id, (frozen, fit)).await?;
    for member in named_members(group.as_ref()) {
        let decided;
        (transaction, decided) =
            permission_decisions(transaction, principal_id, (member, fit)).await?;
        permissions = merged_permissions(permissions, decided.into_iter().skip(1));
    }
    let Some(FrozenGroup {
        group: Some(group),
        members,
        ..
    }) = group
    else {
        return Ok((transaction, permissions));
    };
    permissions.truncate(1);
    if let Some(launching) = permissions.first_mut() {
        launching.allowed = false;
        launching.reason = Some(group_refusal(std::slice::from_ref(group)));
    }
    for (_, member) in members {
        let decided;
        (transaction, decided) =
            permission_decisions(transaction, principal_id, (member, fit)).await?;
        permissions = merged_permissions(permissions, decided.into_iter().skip(1));
    }
    Ok((transaction, permissions))
}

/// Each action decided so far, allowed only when every decision of it allows it, with the first refusal's reason; a group's launching action is decided once over all its members, and the rest per member.
fn merged_permissions(
    mut merged: Vec<AdhocPermission>,
    decided: impl IntoIterator<Item = AdhocPermission>,
) -> Vec<AdhocPermission> {
    for permission in decided {
        match merged
            .iter_mut()
            .find(|known| known.action == permission.action)
        {
            Some(known) if known.allowed && !permission.allowed => *known = permission,
            Some(_) => {}
            None => merged.push(permission),
        }
    }
    merged
}
