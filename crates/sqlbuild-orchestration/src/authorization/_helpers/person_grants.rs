//! A person's live role rows and the side-effect-free decision every person check shares.

use std::collections::BTreeSet;

use serde_json::json;
use uuid::Uuid;

use crate::authorization::_helpers::custom_roles::{custom_coverage, denial_reason, granted_nodes};
use crate::credentials::constants::ANONYMOUS_PRINCIPAL;
use crate::credentials::models::{Action, BuiltinRole, DefaultRole, PermissionScope};
use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::models::{ControlTransaction, Parameter};
use crate::store::types::Row;

const ACTIONS: [Action; 21] = [
    Action::View,
    Action::ViewSql,
    Action::ViewEvidence,
    Action::JobRun,
    Action::RunCancel,
    Action::RunRerun,
    Action::RunRewriteHistory,
    Action::RunPrioritise,
    Action::RunWarehouse,
    Action::RunVars,
    Action::RunLoad,
    Action::RunClone,
    Action::RunJanitor,
    Action::TriggerToggle,
    Action::SensorResetCursor,
    Action::RunAdhoc,
    Action::ConnectionTest,
    Action::LocationRepublish,
    Action::UserManage,
    Action::RoleAssign,
    Action::AuditView,
];

/// How a scope is decided: the granting role label, or the nodes no role covers.
pub(crate) enum GrantDecision {
    Granted(String),
    Denied(Vec<String>),
}

fn role_allows(role: BuiltinRole, action: Action) -> bool {
    use Action::{
        ConnectionTest, JobRun, LocationRepublish, RunAdhoc, RunCancel, RunRerun, TriggerToggle,
        View, ViewSql,
    };
    match role {
        BuiltinRole::Admin => true,
        BuiltinRole::Viewer => action == View,
        BuiltinRole::Operator => {
            matches!(
                action,
                View | JobRun | RunCancel | RunRerun | TriggerToggle | LocationRepublish
            )
        }
        BuiltinRole::Developer => matches!(
            action,
            View | JobRun
                | RunCancel
                | RunRerun
                | TriggerToggle
                | ViewSql
                | RunAdhoc
                | ConnectionTest
                | LocationRepublish
        ),
    }
}

/// A built-in role's actions on every node, in vocabulary order.
pub(crate) fn builtin_actions(role: BuiltinRole) -> Vec<Action> {
    ACTIONS
        .into_iter()
        .filter(|action| role_allows(role, *action))
        .collect()
}

/// The assigned and group roles of an active person for `target`; `None` when the person is disabled or unknown, and none for the anonymous principal.
pub(crate) async fn person_role_rows(
    transaction: ControlTransaction,
    principal_id: Uuid,
    target: Option<String>,
) -> Result<(ControlTransaction, Option<Vec<Row>>), ControlError> {
    if principal_id == ANONYMOUS_PRINCIPAL {
        return Ok((transaction, Some(Vec::new())));
    }
    let (transaction, people) = query(
        transaction,
        "SELECT principal_id FROM sqb_principals WHERE principal_id=$1 AND disabled_at IS NULL",
        vec![Parameter::Id(principal_id)],
    )
    .await?;
    if people.is_empty() {
        return Ok((transaction, None));
    }
    let (transaction, rows) = query(transaction,
        "SELECT r.role_key,r.location_id,r.target,r.group_name,e.resolved_grants_json FROM \
         (SELECT role_key,location_id,target,NULL AS group_name FROM sqb_role_assignments WHERE principal_id=$1 \
          UNION ALL SELECT g.role_key,g.location_id,g.target,g.group_name FROM sqb_person_groups p \
          JOIN sqb_group_roles g ON g.group_name=p.group_name WHERE p.principal_id=$1) r \
         LEFT JOIN sqb_effective_roles e ON e.location_id=r.location_id AND e.role_key=r.role_key AND e.target=$2 \
         ORDER BY r.role_key,r.group_name",
        vec![Parameter::Id(principal_id), Parameter::OptionalText(target)]).await?;
    Ok((transaction, Some(rows)))
}

/// Decide `scope` from role rows loaded for its target: a built-in role, then custom coverage, then the default role.
pub(crate) fn decide_grant(
    rows: &[Row],
    scope: &PermissionScope,
    default_role: DefaultRole,
) -> GrantDecision {
    let rows: Vec<&Row> = rows
        .iter()
        .filter(|row| {
            (row["location_id"].is_null() || row["location_id"] == json!(scope.location_id))
                && (row["target"].is_null() || row["target"] == json!(scope.target))
        })
        .collect();
    let builtin = rows.iter().find(|row| {
        serde_json::from_value::<BuiltinRole>(row["role_key"].clone())
            .is_ok_and(|role| role_allows(role, scope.action))
    });
    if let Some(row) = builtin {
        let role = row["role_key"].as_str().unwrap_or_default();
        return GrantDecision::Granted(match row["group_name"].as_str() {
            Some(group) => format!("group:{group}:{role}"),
            None => role.into(),
        });
    }
    let (granting, missing) = custom_coverage(&rows, scope);
    if !granting.is_empty() && missing.is_empty() {
        return GrantDecision::Granted(granting.join("+"));
    }
    if default_role == DefaultRole::Viewer && role_allows(BuiltinRole::Viewer, scope.action) {
        return GrantDecision::Granted("default:viewer".into());
    }
    if let DefaultRole::AnonymousRunReader { evidence } = default_role
        && (scope.action == Action::View || evidence && scope.action == Action::ViewEvidence)
    {
        return GrantDecision::Granted("anonymous-run-reads".into());
    }
    GrantDecision::Denied(missing)
}

/// The audited and shown reasons `scope` was refused, naming the roles that grant its action there: the
/// built-in roles always, and the location's custom roles covering a missing node (any node when the scope
/// names none) only when the person can view every node of the location's current snapshot, as listing it needs.
pub(crate) async fn refusal(
    transaction: ControlTransaction,
    (rows, default_role): (&[Row], DefaultRole),
    scope: &PermissionScope,
    missing: &[String],
) -> Result<(ControlTransaction, (String, String)), ControlError> {
    let mut roles: Vec<String> = [
        BuiltinRole::Viewer,
        BuiltinRole::Operator,
        BuiltinRole::Developer,
        BuiltinRole::Admin,
    ]
    .into_iter()
    .filter(|role| role_allows(*role, scope.action))
    .filter_map(|role| serde_json::to_value(role).ok()?.as_str().map(String::from))
    .collect();
    let mut transaction = transaction;
    if let (Some(location_id), Some(target)) = (scope.location_id, scope.target.clone()) {
        let nodes;
        (transaction, nodes) = query(
            transaction,
            "SELECT n.node_key FROM sqb_snapshot_nodes n JOIN sqb_current_snapshots c \
             ON c.snapshot_id=n.snapshot_id WHERE c.location_id=$1 AND c.target=$2",
            vec![Parameter::Id(location_id), Parameter::Text(target.clone())],
        )
        .await?;
        let location = PermissionScope {
            action: Action::View,
            location_id: Some(location_id),
            target: Some(target.clone()),
            nodes: nodes
                .iter()
                .map(|row| row["node_key"].as_str().unwrap_or_default().to_string())
                .collect(),
        };
        if matches!(
            decide_grant(rows, &location, default_role),
            GrantDecision::Granted(_)
        ) {
            let custom;
            (transaction, custom) = query(
                transaction,
                "SELECT role_key,resolved_grants_json FROM sqb_effective_roles \
                 WHERE location_id=$1 AND target=$2 ORDER BY role_key",
                vec![Parameter::Id(location_id), Parameter::Text(target)],
            )
            .await?;
            roles.extend(custom.iter().filter_map(|row| {
                let nodes = granted_nodes(&row["resolved_grants_json"], scope.action);
                let covers = if missing.is_empty() {
                    !nodes.is_empty()
                } else {
                    missing.iter().any(|node| nodes.contains(node))
                };
                covers.then(|| row["role_key"].as_str().unwrap_or_default().to_string())
            }));
        }
    }
    Ok((transaction, denial_reason(scope.action, missing, &roles)?))
}

/// Actions granted on every node, or on at least one node of a non-empty set.
pub(crate) fn allowed(
    rows: &[Row],
    (location_id, target): (Option<Uuid>, Option<String>),
    nodes: &BTreeSet<String>,
    default_role: DefaultRole,
) -> Vec<Action> {
    ACTIONS
        .into_iter()
        .filter(|action| {
            let scope = PermissionScope {
                action: *action,
                location_id,
                target: target.clone(),
                nodes: nodes.clone(),
            };
            match decide_grant(rows, &scope, default_role) {
                GrantDecision::Granted(_) => true,
                GrantDecision::Denied(missing) => missing.len() < nodes.len(),
            }
        })
        .collect()
}
