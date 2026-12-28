//! SQLBuild's action vocabulary for the grant decision: every action, what each built-in role allows, and what a request holds without a grant.

use crate::authorization::models::Action;
use dagnet_auth::access::models::BuiltinRole;
use dagnet_auth::access::types::{AccessAction, AmbientGrant};
use dagnet_server::api::models::DefaultRole;

fn role_allows(role: BuiltinRole, action: Action) -> bool {
    use Action::{
        ConnectionTest, DataPreview, JobRun, LocationRepublish, RunAdhoc, RunCancel, RunRerun,
        TriggerToggle, View, ViewSql,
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
                | DataPreview
        ),
    }
}

impl AccessAction for Action {
    fn actions() -> &'static [Self] {
        &[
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
            Action::SnapshotPublish,
            Action::DataPreview,
            Action::UserManage,
            Action::RoleAssign,
            Action::AuditView,
        ]
    }

    fn builtin_allows(role: BuiltinRole, action: Self) -> bool {
        role_allows(role, action)
    }

    const VIEW: Self = Action::View;
    const USER_MANAGE: Self = Action::UserManage;
    const ROLE_ASSIGN: Self = Action::RoleAssign;
}

impl dagnet_server::sensors::types::SensorReadAccess for Action {
    const VIEW_EVIDENCE: Self = Action::ViewEvidence;
    const TRIGGER_TOGGLE: Self = Action::TriggerToggle;
    const SENSOR_RESET_CURSOR: Self = Action::SensorResetCursor;
}

impl dagnet_server::api::types::PersonAction for Action {}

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

impl dagnet_server::access::types::AuditAccess for Action {
    fn audit_view() -> Self {
        Action::AuditView
    }
}
