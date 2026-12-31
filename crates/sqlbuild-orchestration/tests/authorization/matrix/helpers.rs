//! Every person decision the server makes, written as text: each action for each subject, request scope and node set, then the denial audit scopes and the resolved custom-role grants exactly as stored.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use uuid::Uuid;

use crate::authorization::models::Action;
use crate::authorization::tests::location_helpers::create_location;
use crate::authorization::tests::role_helpers::{credentials, denial, role_fixture};
use crate::authorization::tests::test_types::MatrixSubject;
use crate::authorization::types::PermissionScope;
use dagnet_auth::access::main::administrators::assign_builtin_role::assign_builtin_role;
use dagnet_auth::access::main::decisions::authorize_person::authorize_person;
use dagnet_auth::access::models::BuiltinRole;
use dagnet_auth::access::models::{RoleAssignmentRequest, RoleKey};
use dagnet_auth::credentials::constants::ANONYMOUS_PRINCIPAL;
use dagnet_auth::credentials::main::identities::create_principal::create_principal;
use dagnet_server::api::models::DefaultRole;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, TransactionMode};

pub(crate) const ACTIONS: [Action; 23] = [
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
];

const ROLES: [BuiltinRole; 4] = [
    BuiltinRole::Viewer,
    BuiltinRole::Operator,
    BuiltinRole::Developer,
    BuiltinRole::Admin,
];

const NODE_SETS: [&[&str]; 3] = [&[], &["orders"], &["customers", "orders"]];

/// The decision matrix of a freshly migrated store, with locations and people replaced by their names so both backends and every run write the same text.
pub(crate) async fn decision_matrix(store: &ControlStore) -> String {
    let fixture = role_fixture(store).await;
    let other = create_location(store, "returns", "orders-admin")
        .await
        .expect("second location");
    let assignment_scopes: [(&str, Option<Uuid>, Option<&str>); 3] = [
        ("installation", None, None),
        ("location", Some(fixture.location_id), None),
        ("target", Some(fixture.location_id), Some("development")),
    ];
    let mut out = String::from("# assignments\n");
    let mut subjects = vec![
        MatrixSubject {
            label: "custom-role member".into(),
            principal: fixture.member_id,
            default_role: DefaultRole::None,
        },
        MatrixSubject {
            label: "first administrator".into(),
            principal: credentials(&fixture.administrator),
            default_role: DefaultRole::None,
        },
    ];
    for role in ROLES {
        for (scope_label, location_id, target) in assignment_scopes {
            let label = format!("{} at {scope_label}", role_name(role));
            let principal = create_principal(store, &fixture.context, &label.replace(' ', "-"))
                .await
                .expect("person");
            let assigned = assign_builtin_role::<Action>(
                store,
                (&fixture.context, credentials(&fixture.administrator)),
                &RoleAssignmentRequest {
                    principal_id: principal,
                    role: RoleKey::Builtin(role),
                    location_id,
                    target: target.map(Into::into),
                    revoke: false,
                },
            )
            .await
            .map_err(denial);
            writeln!(out, "{label}: {assigned:?}").expect("write");
            subjects.push(MatrixSubject {
                label,
                principal,
                default_role: DefaultRole::None,
            });
        }
    }
    let unassigned = create_principal(store, &fixture.context, "unassigned-person")
        .await
        .expect("person");
    for (label, default_role) in [
        ("unassigned person", DefaultRole::None),
        ("unassigned person, default viewer", DefaultRole::Viewer),
    ] {
        subjects.push(MatrixSubject {
            label: label.into(),
            principal: unassigned,
            default_role,
        });
    }
    for (label, default_role) in [
        ("anonymous", DefaultRole::None),
        ("anonymous, default viewer", DefaultRole::Viewer),
        (
            "anonymous run reader",
            DefaultRole::AnonymousRunReader { evidence: false },
        ),
        (
            "anonymous run reader with evidence",
            DefaultRole::AnonymousRunReader { evidence: true },
        ),
    ] {
        subjects.push(MatrixSubject {
            label: label.into(),
            principal: ANONYMOUS_PRINCIPAL,
            default_role,
        });
    }
    let request_scopes: [(&str, Option<Uuid>, Option<&str>); 5] = [
        ("installation", None, None),
        (
            "orders/development",
            Some(fixture.location_id),
            Some("development"),
        ),
        (
            "orders/production",
            Some(fixture.location_id),
            Some("production"),
        ),
        ("orders/no target", Some(fixture.location_id), None),
        ("returns/development", Some(other), Some("development")),
    ];
    let mut reasons: Vec<String> = Vec::new();
    out.push_str("\n# decisions (action=granting role, action!denial reason number)\n");
    for subject in &subjects {
        for (scope_label, location_id, target) in request_scopes {
            for nodes in NODE_SETS {
                let mut line = format!(
                    "{} | {scope_label} | [{}] |",
                    subject.label,
                    nodes.join(",")
                );
                for action in ACTIONS {
                    let scope = PermissionScope {
                        action,
                        location_id,
                        target: target.map(Into::into),
                        nodes: nodes.iter().map(|node| (*node).into()).collect(),
                    };
                    let decision = authorize_person(
                        begin(store, TransactionMode::Write).await.expect("begin"),
                        (&fixture.context, subject.principal),
                        &scope,
                        subject.default_role,
                    )
                    .await;
                    let name = action_name(action);
                    let entry = decision
                        .map(|(_, context)| format!("={}", context.granting_role))
                        .unwrap_or_else(|error| {
                            let reason = denial(error);
                            let number = reasons
                                .iter()
                                .position(|known| *known == reason)
                                .unwrap_or_else(|| {
                                    reasons.push(reason);
                                    reasons.len() - 1
                                });
                            format!("!{number}")
                        });
                    write!(line, " {name}{entry}").expect("write");
                }
                out.push_str(&line);
                out.push('\n');
            }
        }
    }
    out.push_str("\n# denial reasons\n");
    for (number, reason) in reasons.iter().enumerate() {
        writeln!(out, "{number}: {reason}").expect("write");
    }
    let mut names: Vec<(Uuid, String)> = vec![
        (fixture.location_id, "<orders>".into()),
        (other, "<returns>".into()),
    ];
    names.extend(
        subjects
            .iter()
            .map(|subject| (subject.principal, format!("<{}>", subject.label))),
    );
    out.push_str("\n# denial audit scope_json, distinct, in first-written order\n");
    let (transaction, rows) = query(
        begin(store, TransactionMode::Read).await.expect("begin"),
        "SELECT CAST(scope_json AS TEXT) AS scope, CAST(after_json AS TEXT) AS after FROM sqb_security_audit \
         WHERE action='authorization.denied' ORDER BY storage_id, event_id",
        Vec::new(),
    )
    .await
    .expect("audit");
    let mut seen = BTreeSet::new();
    rows.iter()
        .map(|row| named(row["scope"].as_str().expect("scope text"), &names))
        .filter(|scope| seen.insert(scope.clone()))
        .for_each(|scope| writeln!(out, "{scope}").expect("write"));
    writeln!(out, "({} denial rows)", rows.len()).expect("write");
    out.push_str("\n# resolved_grants_json\n");
    let (_, rows) = query(
        transaction,
        "SELECT target, role_key, CAST(resolved_grants_json AS TEXT) AS grants FROM sqb_effective_roles \
         ORDER BY target, role_key",
        Vec::new(),
    )
    .await
    .expect("effective roles");
    for row in &rows {
        writeln!(
            out,
            "{} {}: {}",
            row["target"],
            row["role_key"],
            named(row["grants"].as_str().expect("grants text"), &names)
        )
        .expect("write");
    }
    out
}

pub(crate) fn named(text: &str, names: &[(Uuid, String)]) -> String {
    names.iter().fold(text.to_owned(), |text, (id, name)| {
        text.replace(&id.to_string(), name)
    })
}

pub(crate) fn action_name(action: Action) -> String {
    serde_json::to_value(action)
        .expect("action name")
        .as_str()
        .expect("action text")
        .into()
}

fn role_name(role: BuiltinRole) -> String {
    serde_json::to_value(role)
        .expect("role name")
        .as_str()
        .expect("role text")
        .into()
}
