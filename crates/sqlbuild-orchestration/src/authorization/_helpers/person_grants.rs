//! A person's live role rows and the side-effect-free decision every person check shares.

use std::collections::BTreeSet;

use serde_json::json;
use uuid::Uuid;

use crate::authorization::_helpers::custom_roles::custom_coverage;
use crate::authorization::models::{Action, BuiltinRole, DefaultRole, PermissionScope};
use crate::authorization::types::{AccessAction, AmbientGrant};
use dagnet_auth::credentials::constants::ANONYMOUS_PRINCIPAL;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use dagnet_store::store::types::Row;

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

impl AccessAction for Action {
    fn actions() -> &'static [Self] {
        &ACTIONS
    }

    fn builtin_allows(role: BuiltinRole, action: Self) -> bool {
        role_allows(role, action)
    }
}

impl AmbientGrant<Action> for DefaultRole {
    /// `default:viewer` for what a viewer may do; `anonymous-run-reads` for view, and view.evidence when `evidence`.
    fn ambient_grant(&self, action: Action) -> Option<String> {
        if *self == DefaultRole::Viewer && role_allows(BuiltinRole::Viewer, action) {
            return Some("default:viewer".into());
        }
        if let DefaultRole::AnonymousRunReader { evidence } = *self
            && (action == Action::View || evidence && action == Action::ViewEvidence)
        {
            return Some("anonymous-run-reads".into());
        }
        None
    }
}

/// A built-in role's actions on every node, in vocabulary order.
pub(crate) fn builtin_actions<A: AccessAction>(role: BuiltinRole) -> Vec<A> {
    A::actions()
        .iter()
        .copied()
        .filter(|action| A::builtin_allows(role, *action))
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
pub(crate) fn decide_grant<A: AccessAction>(
    rows: &[Row],
    scope: &PermissionScope<A>,
    default_role: impl AmbientGrant<A>,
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
            .is_ok_and(|role| A::builtin_allows(role, scope.action))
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
    if let Some(role) = default_role.ambient_grant(scope.action) {
        return GrantDecision::Granted(role);
    }
    GrantDecision::Denied(missing)
}

/// Actions granted on every node, or on at least one node of a non-empty set.
pub(crate) fn allowed<A: AccessAction>(
    rows: &[Row],
    (location_id, target): (Option<Uuid>, Option<String>),
    nodes: &BTreeSet<String>,
    default_role: impl AmbientGrant<A> + Copy,
) -> Vec<A> {
    A::actions()
        .iter()
        .copied()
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
