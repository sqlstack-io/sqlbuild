//! The person decisions the first matrix leaves out: group roles, disabled people, service accounts, several custom roles held together, long denial node lists, a person read with the anonymous run-read default, and the other decision entry points.

use crate::authorization::constants::SERVICE_KEY_PREFIX;
use crate::authorization::models::Action;
use std::collections::BTreeSet;
use std::fmt::Write as _;

use serde_json::json;
use uuid::Uuid;

use crate::authorization::main::decisions::decide_person_scopes::decide_person_scopes;
use crate::authorization::main::people::read_person_access::read_person_access;
use crate::authorization::main::roles::publish_group_roles::publish_group_roles;
use crate::authorization::models::DefaultRole;
use crate::authorization::tests::matrix_helpers::{ACTIONS, action_name, named};
use crate::authorization::tests::role_helpers::{
    SUPPORT_ROLE, assign, denial, orders_grant, role_fixture,
};
use crate::authorization::tests::test_types::MatrixSubject;
use crate::authorization::types::PermissionScope;
use crate::runs::tests::helpers::snapshot;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use dagnet_auth::access::main::administrators::person_assigns_roles::person_assigns_roles;
use dagnet_auth::access::main::decisions::authorize_person::authorize_person;
use dagnet_auth::access::main::service_accounts::create_service_account::create_service_account;
use dagnet_auth::access::models::BuiltinRole;
use dagnet_auth::access::models::{NewServiceAccount, ServiceAccountAuthority};
use dagnet_auth::access::models::{RoleAssignmentRequest, RoleKey};
use dagnet_auth::credentials::main::identities::create_principal::create_principal;
use dagnet_server::api::models::GroupRole;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter, TransactionMode};

const CUSTOMERS_ROLE: &str = "customers_support";

/// The extended matrix of a freshly migrated store, with locations and people replaced by their names.
pub(crate) async fn extended_matrix(store: &ControlStore) -> String {
    let fixture = role_fixture(store).await;
    let location = fixture.location_id;
    let administrator = (&fixture.context, &fixture.administrator);
    let mut input = snapshot(location);
    input.generation = 2;
    input.documents.insert(
        "roles".into(),
        json!({
            SUPPORT_ROLE: {"description": "Answer order questions", "grants": [orders_grant(json!(["view"]), &["orders"])]},
            CUSTOMERS_ROLE: {"description": "Answer customer questions", "grants": [
                {"nodes": ["tag:customers"], "permissions": ["view", "run.adhoc"], "resolved_nodes": {"tag:customers": ["customers"]}}
            ]},
        }),
    );
    publish_snapshot(store, &input)
        .await
        .expect("publish two roles");
    let context = &fixture.context;
    let person = |name: &'static str| async move {
        create_principal(store, context, name)
            .await
            .expect("person")
    };
    let assignment =
        |principal_id: Uuid, role: RoleKey, location_id: Option<Uuid>| RoleAssignmentRequest {
            principal_id,
            role,
            location_id,
            target: None,
            revoke: false,
        };
    let two_custom = person("two-custom-roles").await;
    assign(
        store,
        administrator,
        assignment(
            two_custom,
            RoleKey::Custom(SUPPORT_ROLE.into()),
            Some(location),
        ),
    )
    .await;
    assign(
        store,
        administrator,
        assignment(
            two_custom,
            RoleKey::Custom(CUSTOMERS_ROLE.into()),
            Some(location),
        ),
    )
    .await;
    let viewer_and_custom = person("viewer-and-custom").await;
    assign(
        store,
        administrator,
        assignment(
            viewer_and_custom,
            BuiltinRole::Viewer.into(),
            Some(location),
        ),
    )
    .await;
    assign(
        store,
        administrator,
        assignment(
            viewer_and_custom,
            RoleKey::Custom(CUSTOMERS_ROLE.into()),
            Some(location),
        ),
    )
    .await;
    let disabled = person("disabled-developer").await;
    assign(
        store,
        administrator,
        assignment(disabled, BuiltinRole::Developer.into(), None),
    )
    .await;
    let custom_and_group = person("custom-and-group-operator").await;
    assign(
        store,
        administrator,
        assignment(
            custom_and_group,
            RoleKey::Custom(CUSTOMERS_ROLE.into()),
            Some(location),
        ),
    )
    .await;
    let group_operator = person("group-operator").await;
    let group_custom = person("group-custom").await;
    publish_group_roles(
        store,
        &[
            GroupRole {
                group: "ops-team".into(),
                role: BuiltinRole::Operator.into(),
                location_id: Some(location),
                target: None,
            },
            GroupRole {
                group: "support-team".into(),
                role: RoleKey::Custom(CUSTOMERS_ROLE.into()),
                location_id: Some(location),
                target: Some("development".into()),
            },
        ],
    )
    .await
    .expect("group roles");
    let memberships = [
        (group_operator, "ops-team"),
        (group_custom, "support-team"),
        (custom_and_group, "ops-team"),
    ];
    let mut transaction = begin(store, TransactionMode::Write).await.expect("begin");
    for (principal, group) in memberships {
        (transaction, _) = query(
            transaction,
            "INSERT INTO sqb_person_groups (principal_id,group_name) VALUES ($1,$2)",
            vec![Parameter::Id(principal), Parameter::Text(group.into())],
        )
        .await
        .expect("group membership");
    }
    let now = transaction.now;
    (transaction, _) = query(
        transaction,
        "UPDATE sqb_principals SET disabled_at=$1 WHERE principal_id=$2",
        vec![Parameter::Time(now), Parameter::Id(disabled)],
    )
    .await
    .expect("disable");
    commit(transaction).await.expect("fixture committed");
    let service = create_service_account::<Action>(
        store,
        (&fixture.context, ServiceAccountAuthority::Owner),
        (
            &NewServiceAccount {
                name: "orders-deploy".into(),
                description: None,
                role: BuiltinRole::Operator,
            },
            None,
        ),
        SERVICE_KEY_PREFIX,
    )
    .await
    .expect("service account")
    .account
    .principal_id;
    let unknown = Uuid::from_u128(0x5eed);
    let unassigned = person("unassigned-person").await;
    let subjects = [
        ("two custom roles", two_custom, DefaultRole::None),
        (
            "custom role and a group operator",
            custom_and_group,
            DefaultRole::None,
        ),
        (
            "viewer and a custom role",
            viewer_and_custom,
            DefaultRole::None,
        ),
        ("disabled developer", disabled, DefaultRole::Viewer),
        ("group operator", group_operator, DefaultRole::None),
        (
            "group custom role at target",
            group_custom,
            DefaultRole::None,
        ),
        ("operator service account", service, DefaultRole::None),
        ("unknown principal", unknown, DefaultRole::Viewer),
        (
            "person, anonymous run reader with evidence",
            unassigned,
            DefaultRole::AnonymousRunReader { evidence: true },
        ),
        ("custom-role member", fixture.member_id, DefaultRole::None),
    ]
    .map(|(label, principal, default_role)| MatrixSubject {
        label: label.into(),
        principal,
        default_role,
    });
    let many: Vec<String> = (0..25).map(|index| format!("node_{index:02}")).collect();
    let node_sets: [(&str, BTreeSet<String>); 5] = [
        ("[]", BTreeSet::new()),
        ("[customers]", ["customers".to_owned()].into()),
        ("[orders]", ["orders".to_owned()].into()),
        (
            "[customers,orders]",
            ["customers".to_owned(), "orders".to_owned()].into(),
        ),
        ("[25 uncovered nodes]", many.into_iter().collect()),
    ];
    let request_scopes: [(&str, Option<Uuid>, Option<&str>); 3] = [
        ("installation", None, None),
        ("orders/development", Some(location), Some("development")),
        ("orders/production", Some(location), Some("production")),
    ];
    let mut out = String::from("# decisions (action=granting role, action!denial reason)\n");
    for subject in &subjects {
        for (scope_label, location_id, target) in request_scopes {
            for (nodes_label, nodes) in &node_sets {
                let mut line = format!("{} | {scope_label} | {nodes_label} |", subject.label);
                for action in ACTIONS {
                    let scope = PermissionScope {
                        action,
                        location_id,
                        target: target.map(Into::into),
                        nodes: nodes.clone(),
                    };
                    let entry = authorize_person(
                        begin(store, TransactionMode::Write).await.expect("begin"),
                        (&fixture.context, subject.principal),
                        &scope,
                        subject.default_role,
                    )
                    .await
                    .map(|(_, context)| format!("={}", context.granting_role))
                    .unwrap_or_else(|error| format!("!{}", denial(error)));
                    write!(line, " {}{entry}", action_name(action)).expect("write");
                }
                out.push_str(&line);
                out.push('\n');
            }
        }
    }
    out.push_str("\n# decide_person_scopes at orders/development\n");
    for subject in &subjects {
        for (nodes_label, nodes) in &node_sets {
            let scopes: Vec<PermissionScope> = ACTIONS
                .iter()
                .map(|action| PermissionScope {
                    action: *action,
                    location_id: Some(location),
                    target: Some("development".into()),
                    nodes: nodes.clone(),
                })
                .collect();
            let (transaction, grants) = decide_person_scopes(
                begin(store, TransactionMode::Read).await.expect("begin"),
                subject.principal,
                ("development", &scopes),
            )
            .await
            .expect("scopes");
            commit(transaction).await.expect("commit");
            writeln!(out, "{} | {nodes_label} | {grants:?}", subject.label).expect("write");
        }
    }
    let mut names: Vec<(Uuid, String)> = vec![(location, "<orders>".into())];
    names.extend(
        subjects
            .iter()
            .map(|subject| (subject.principal, format!("<{}>", subject.label))),
    );
    out.push_str("\n# read_person_access and person_assigns_roles\n");
    for subject in &subjects {
        let access = read_person_access(store, subject.principal, subject.default_role)
            .await
            .expect("access");
        let (transaction, assigns) = person_assigns_roles::<Action>(
            begin(store, TransactionMode::Read).await.expect("begin"),
            subject.principal,
        )
        .await
        .expect("assigns");
        commit(transaction).await.expect("commit");
        let access = named(
            &serde_json::to_string(&access).expect("access json"),
            &names,
        );
        writeln!(
            out,
            "{} | assigns roles: {assigns} | {access}",
            subject.label
        )
        .expect("write");
    }
    out.push_str("\n# denial audit scope_json and after_json, distinct, in first-written order\n");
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
        .map(|row| {
            let after: serde_json::Value =
                serde_json::from_str(row["after"].as_str().expect("after text")).expect("after");
            format!(
                "{} -> {}",
                named(row["scope"].as_str().expect("scope text"), &names),
                after["reason"]
            )
        })
        .filter(|line| seen.insert(line.clone()))
        .for_each(|line| writeln!(out, "{line}").expect("write"));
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
