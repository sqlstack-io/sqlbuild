//! Project role grants take effect on publish and follow selector coverage per snapshot.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::json;
use uuid::Uuid;

use crate::authorization::main::roles::compile_roles::compile_roles;
use crate::authorization::models::Action;
use crate::authorization::tests::role_helpers::{
    SUPPORT_ROLE, administrator_trigger_change, assign, authorize_member, developer_grants,
    member_listings, member_trigger_change, member_trigger_changes, orders_grant,
    publish_customers_trigger, publish_support_role, role_changes, role_fixture,
};
use crate::authorization::tests::test_types::{
    DiscoveredViewTestCase, ProjectRoleTestCase, RefusalRolesTestCase, RolesFileTestCase,
    UnreadableJobToggleTestCase,
};
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::tests::helpers::{rows, snapshot};
use crate::scheduler::tests::contracts::helpers::store_old_job_definitions;
use crate::snapshots::constants::UNREADABLE_PUBLICATION;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::snapshots::models::SnapshotNode;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_auth::access::models::{RoleAssignmentRequest, RoleKey};
use dagnet_auth::credentials::main::identities::create_principal::create_principal;
use dagnet_server::access::main::list_role_definitions::list_role_definitions;
use dagnet_server::api::main::identity::publish_group_roles::publish_group_roles;
use dagnet_server::api::models::{DefaultRole, GroupRole};
use dagnet_server::discovered_sets::main::read_person_discovered::read_person_discovered;
use dagnet_server::scheduler::models::TriggerChange;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{Parameter, TransactionMode};

const ALL_NODES: &[&str] = &["customers", "inventory", "orders", "products"];
const TOGGLE_DENIED: &str = "missing trigger.toggle permission for this target; granted by roles: operator, developer, admin";
const ADHOC_DENIED: &str =
    "missing run.adhoc permission for this target; granted by roles: developer, admin";

#[test]
fn given_published_selector_when_it_matches_more_nodes_then_coverage_grows_on_publish() {
    let test_cases = [
        ProjectRoleTestCase {
            description: "SQLite widens coverage of an unchanged selector on publish",
            backend: Backend::Sqlite,
            expected_before: Err(ADHOC_DENIED),
            expected_after: Ok(SUPPORT_ROLE),
        },
        ProjectRoleTestCase {
            description: "PostgreSQL widens coverage of an unchanged selector on publish",
            backend: Backend::Postgres,
            expected_before: Err(ADHOC_DENIED),
            expected_after: Ok(SUPPORT_ROLE),
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let roles = role_fixture(store).await;
            let grants = |nodes: &[&str]| developer_grants("tag:orders", nodes);
            publish_support_role(store, roles.location_id, (2, grants(&["orders"]))).await;
            let adhoc = (Action::RunAdhoc, ["customers", "orders"].as_slice());
            assert_eq!(
                authorize_member(store, &roles, adhoc)
                    .await
                    .as_deref()
                    .map_err(String::as_str),
                test_case.expected_before,
                "{}: an ad-hoc run needs every written node",
                test_case.description
            );
            publish_support_role(
                store,
                roles.location_id,
                (3, grants(&["customers", "orders"])),
            )
            .await;
            assert_eq!(
                authorize_member(store, &roles, adhoc)
                    .await
                    .as_deref()
                    .map_err(String::as_str),
                test_case.expected_after,
                "{}",
                test_case.description
            );
            assert_eq!(
                authorize_member(store, &roles, (Action::ViewSql, &["customers"]))
                    .await
                    .as_deref()
                    .map_err(String::as_str),
                test_case.expected_after,
                "{}: view.sql follows the same coverage",
                test_case.description
            );
            assert_eq!(
                role_changes(store).await,
                [
                    (1, "added".to_owned()),
                    (2, "changed".to_owned()),
                    (3, "changed".to_owned())
                ],
                "{}: the new role, the dropped view grant and the grown coverage enter the change feed",
                test_case.description
            );
            publish_group_roles(
                store,
                &[GroupRole {
                    group: "support-team".into(),
                    role: RoleKey::Custom(SUPPORT_ROLE.into()),
                    location_id: Some(roles.location_id),
                    target: None,
                }],
            )
            .await
            .expect("group mapping");
            let grouped = create_principal(store, &roles.context, "support-lead")
                .await
                .expect("group member");
            for principal in [grouped, roles.member_id] {
                let transaction = begin(store, TransactionMode::Write)
                    .await
                    .expect("group membership");
                let (transaction, _) = query(
                    transaction,
                    "INSERT INTO sqb_person_groups (principal_id,group_name) VALUES ($1,$2)",
                    vec![
                        Parameter::Id(principal),
                        Parameter::Text("support-team".into()),
                    ],
                )
                .await
                .expect("member of the group");
                commit(transaction).await.expect("membership committed");
            }
            let definitions = list_role_definitions::<Action>(
                store,
                (&roles.context, roles.administrator.identity.principal_id),
                (roles.location_id, "development"),
            )
            .await
            .expect("role definitions");
            assert_eq!(
                definitions
                    .iter()
                    .map(|role| (role.key.as_str(), role.builtin, role.holders))
                    .collect::<Vec<_>>(),
                [
                    ("viewer", true, 0),
                    ("operator", true, 0),
                    ("developer", true, 0),
                    ("admin", true, 1),
                    (SUPPORT_ROLE, false, 2)
                ],
                "{}: built-in roles, then the published role, each counting a person once whether assigned directly or through a group",
                test_case.description
            );
            assert_eq!(
                definitions[0].grants[0].permissions,
                [Action::View],
                "a viewer views every node"
            );
            let support = &definitions[4];
            assert_eq!(
                support.description.as_deref(),
                Some("Answer order questions")
            );
            assert_eq!(
                support.grants[0].matched,
                BTreeMap::from([(
                    "tag:orders".to_owned(),
                    vec!["customers".to_owned(), "orders".to_owned()]
                )]),
                "each selector shows the nodes it matched at the latest publish"
            );
            assert!(
                matches!(
                    list_role_definitions::<Action>(
                        store,
                        (&roles.context, roles.member_id),
                        (roles.location_id, "development"),
                    )
                    .await,
                    Err(ControlError::Denied { .. })
                ),
                "people without role.assign everywhere cannot read role definitions"
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_selector_resolving_to_no_nodes_when_published_then_it_grants_nothing() {
    let test_cases = [
        ProjectRoleTestCase {
            description: "SQLite grants nothing for an empty resolution",
            backend: Backend::Sqlite,
            expected_before: Ok(SUPPORT_ROLE),
            expected_after: Err(
                "missing view permission for this target; granted by roles: viewer, operator, developer, admin",
            ),
        },
        ProjectRoleTestCase {
            description: "PostgreSQL grants nothing for an empty resolution",
            backend: Backend::Postgres,
            expected_before: Ok(SUPPORT_ROLE),
            expected_after: Err(
                "missing view permission for this target; granted by roles: viewer, operator, developer, admin",
            ),
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let roles = role_fixture(store).await;
            assert_eq!(
                authorize_member(store, &roles, (Action::View, &[]))
                    .await
                    .as_deref()
                    .map_err(String::as_str),
                test_case.expected_before,
                "{}: the resolved grant allows view",
                test_case.description
            );
            publish_support_role(
                store,
                roles.location_id,
                (2, json!([orders_grant(json!(["view", "run.adhoc"]), &[])])),
            )
            .await;
            assert_eq!(
                authorize_member(store, &roles, (Action::View, &[]))
                    .await
                    .as_deref()
                    .map_err(String::as_str),
                test_case.expected_after,
                "{}: a location-scoped action needs a grant that resolved to a node",
                test_case.description
            );
            assert_eq!(
                authorize_member(store, &roles, (Action::RunAdhoc, &["orders"]))
                    .await
                    .as_deref()
                    .map_err(String::as_str),
                Err(
                    "missing run.adhoc permission for this target; granted by roles: developer, admin"
                ),
                "{}: the denial names no node",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_grant_outside_a_triggers_job_when_the_member_overrides_it_then_both_trigger_actions_are_denied()
 {
    let test_cases = [
        ProjectRoleTestCase {
            description: "SQLite authorizes trigger overrides on the job's write set",
            backend: Backend::Sqlite,
            expected_before: Err(
                "missing trigger.toggle permission for this target; granted by roles: operator, developer, admin",
            ),
            expected_after: Err(
                "missing sensor.reset_cursor permission for this target; granted by roles: admin",
            ),
        },
        ProjectRoleTestCase {
            description: "PostgreSQL authorizes trigger overrides on the job's write set",
            backend: Backend::Postgres,
            expected_before: Err(
                "missing trigger.toggle permission for this target; granted by roles: operator, developer, admin",
            ),
            expected_after: Err(
                "missing sensor.reset_cursor permission for this target; granted by roles: admin",
            ),
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let roles = role_fixture(store).await;
            let grants = |nodes: &[&str]| {
                json!([orders_grant(
                    json!(["view", "trigger.toggle", "sensor.reset_cursor"]),
                    nodes
                )])
            };
            publish_customers_trigger(store, roles.location_id, (2, grants(&["orders"]))).await;
            assert_eq!(
                member_trigger_change(store, &roles, TriggerChange::Pause)
                    .await
                    .map(|_| SUPPORT_ROLE)
                    .as_ref()
                    .map(|role| *role)
                    .map_err(String::as_str),
                test_case.expected_before,
                "{}: an orders-only grant cannot pause a customers-only trigger",
                test_case.description
            );
            assert_eq!(
                member_trigger_change(store, &roles, TriggerChange::ResetCursor)
                    .await
                    .map(|_| SUPPORT_ROLE)
                    .as_ref()
                    .map(|role| *role)
                    .map_err(String::as_str),
                test_case.expected_after,
                "{}: nor reset its cursor",
                test_case.description
            );
            publish_customers_trigger(
                store,
                roles.location_id,
                (3, grants(&["customers", "orders"])),
            )
            .await;
            assert_eq!(
                member_trigger_change(store, &roles, TriggerChange::Pause).await,
                Ok(true),
                "{}: coverage of the job's write set allows the pause",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_schedule_whose_job_cannot_be_read_when_a_member_toggles_it_then_pause_and_resume_need_the_whole_target()
 {
    let test_cases = [
        UnreadableJobToggleTestCase {
            description: "SQLite pauses and resumes an unreadable job's schedule with the whole target",
            backend: Backend::Sqlite,
            nodes: ALL_NODES,
            earlier_forms: &["project"],
            expected_outcomes: [Ok(true), Ok(true), Err(UNREADABLE_PUBLICATION)],
            expected_statuses: ["paused", "running", "running"],
        },
        UnreadableJobToggleTestCase {
            description: "SQLite refuses an unreadable job's schedule with only that job's nodes",
            backend: Backend::Sqlite,
            nodes: &["customers"],
            earlier_forms: &["project"],
            expected_outcomes: [
                Err(TOGGLE_DENIED),
                Err(TOGGLE_DENIED),
                Err(UNREADABLE_PUBLICATION),
            ],
            expected_statuses: ["running", "running", "running"],
        },
        UnreadableJobToggleTestCase {
            description: "SQLite still toggles a readable job's schedule with only that job's nodes",
            backend: Backend::Sqlite,
            nodes: &["customers"],
            earlier_forms: &[],
            expected_outcomes: [Ok(true), Ok(true), Ok(true)],
            expected_statuses: ["paused", "running", "running"],
        },
        UnreadableJobToggleTestCase {
            description: "SQLite still refuses a readable job's schedule without that job's nodes",
            backend: Backend::Sqlite,
            nodes: &["orders"],
            earlier_forms: &[],
            expected_outcomes: [Err(TOGGLE_DENIED), Err(TOGGLE_DENIED), Err(TOGGLE_DENIED)],
            expected_statuses: ["running", "running", "running"],
        },
        UnreadableJobToggleTestCase {
            description: "PostgreSQL pauses and resumes an unreadable job's schedule with the whole target",
            backend: Backend::Postgres,
            nodes: ALL_NODES,
            earlier_forms: &["project"],
            expected_outcomes: [Ok(true), Ok(true), Err(UNREADABLE_PUBLICATION)],
            expected_statuses: ["paused", "running", "running"],
        },
        UnreadableJobToggleTestCase {
            description: "PostgreSQL refuses an unreadable job's schedule with only that job's nodes",
            backend: Backend::Postgres,
            nodes: &["customers"],
            earlier_forms: &["project"],
            expected_outcomes: [
                Err(TOGGLE_DENIED),
                Err(TOGGLE_DENIED),
                Err(UNREADABLE_PUBLICATION),
            ],
            expected_statuses: ["running", "running", "running"],
        },
        UnreadableJobToggleTestCase {
            description: "PostgreSQL still toggles a readable job's schedule with only that job's nodes",
            backend: Backend::Postgres,
            nodes: &["customers"],
            earlier_forms: &[],
            expected_outcomes: [Ok(true), Ok(true), Ok(true)],
            expected_statuses: ["paused", "running", "running"],
        },
        UnreadableJobToggleTestCase {
            description: "PostgreSQL still refuses a readable job's schedule without that job's nodes",
            backend: Backend::Postgres,
            nodes: &["orders"],
            earlier_forms: &[],
            expected_outcomes: [Err(TOGGLE_DENIED), Err(TOGGLE_DENIED), Err(TOGGLE_DENIED)],
            expected_statuses: ["running", "running", "running"],
        },
    ];
    let mut completed = 0;
    for test_case in test_cases {
        run(async {
            let fixture = open_test_store(test_case.backend)
                .await
                .expect("required backend");
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let roles = role_fixture(store).await;
            let grants = json!([orders_grant(
                json!(["view", "trigger.toggle"]),
                test_case.nodes
            )]);
            publish_customers_trigger(store, roles.location_id, (2, grants)).await;
            for form in test_case.earlier_forms {
                store_old_job_definitions(store, form).await;
            }
            let mut outcomes: Vec<Result<bool, String>> = Vec::new();
            let mut statuses: Vec<String> = Vec::new();
            for change in [
                TriggerChange::Pause,
                TriggerChange::Enable { resume: None },
                TriggerChange::ResetDefault { resume: None },
            ] {
                outcomes.push(member_trigger_change(store, &roles, change).await);
                let state = rows(store, "SELECT status FROM sqb_trigger_state", vec![]).await;
                statuses.push(state[0]["status"].as_str().expect("status").to_owned());
            }
            assert_eq!(
                (outcomes, statuses),
                (
                    test_case
                        .expected_outcomes
                        .map(|expected| expected.map_err(str::to_owned))
                        .to_vec(),
                    test_case.expected_statuses.map(str::to_owned).to_vec(),
                ),
                "{}",
                test_case.description
            );
            completed += 1;
            close_test_store(fixture).await;
        });
    }
    assert_eq!(completed, 8, "both backends run");
}

#[test]
fn given_trigger_overrides_when_a_member_reads_their_history_then_only_full_view_sees_them_newest_first()
 {
    let test_cases = [
        ProjectRoleTestCase {
            description: "SQLite trigger history needs view on every node",
            backend: Backend::Sqlite,
            expected_before: Err(
                "missing view permission for this target; granted by roles: viewer, operator, developer, admin",
            ),
            expected_after: Ok("orders-admin"),
        },
        ProjectRoleTestCase {
            description: "PostgreSQL trigger history needs view on every node",
            backend: Backend::Postgres,
            expected_before: Err(
                "missing view permission for this target; granted by roles: viewer, operator, developer, admin",
            ),
            expected_after: Ok("orders-admin"),
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let roles = role_fixture(store).await;
            let view = |nodes: &[&str]| json!([orders_grant(json!(["view"]), nodes)]);
            publish_customers_trigger(store, roles.location_id, (2, view(&["orders"]))).await;
            let trigger_id = administrator_trigger_change(
                store,
                &roles,
                (
                    TriggerChange::Pause,
                    "Hold while postgres://orders:orders-db-pass@warehouse.example.test/orders rotates",
                ),
            )
            .await;
            administrator_trigger_change(
                store,
                &roles,
                (TriggerChange::Enable { resume: None }, "Rotation done"),
            )
            .await;
            assert_eq!(
                member_trigger_changes(store, &roles, trigger_id)
                    .await
                    .map(|_| ()),
                test_case.expected_before.map(|_| ()).map_err(str::to_owned),
                "{}: part coverage is denied, not filtered",
                test_case.description
            );
            assert_eq!(
                member_trigger_changes(store, &roles, Uuid::now_v7())
                    .await
                    .map(|_| ()),
                test_case.expected_before.map(|_| ()).map_err(str::to_owned),
                "{}: an unknown trigger is refused alike",
                test_case.description
            );
            publish_customers_trigger(
                store,
                roles.location_id,
                (3, view(&["customers", "inventory", "orders", "products"])),
            )
            .await;
            let changes = member_trigger_changes(store, &roles, trigger_id)
                .await
                .expect("full coverage reads the history")
                .expect("published trigger");
            assert_eq!(
                changes
                    .iter()
                    .map(|change| (
                        change.change.clone(),
                        change.actor_name.as_deref(),
                        change.reason.as_str()
                    ))
                    .collect::<Vec<_>>(),
                [
                    (
                        TriggerChange::Enable { resume: None },
                        test_case.expected_after.ok(),
                        "Rotation done"
                    ),
                    (
                        TriggerChange::Pause,
                        test_case.expected_after.ok(),
                        "Hold while postgres://orders:[REDACTED]@warehouse.example.test/orders rotates"
                    ),
                ],
                "{}: newest first, with the person's name and a redacted reason",
                test_case.description
            );
            assert!(
                changes
                    .iter()
                    .all(|change| change.actor.starts_with("principal:")),
                "{}: the audited actor is kept",
                test_case.description
            );
            assert_eq!(
                member_trigger_changes(store, &roles, Uuid::now_v7()).await,
                Ok(None),
                "{}: an unknown trigger is not found once the listing is allowed",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_view_grant_on_part_of_the_location_when_listing_then_each_listing_is_denied_until_full_coverage()
 {
    let test_cases = [
        ProjectRoleTestCase {
            description: "SQLite location listings need view on every node",
            backend: Backend::Sqlite,
            expected_before: Err(
                "missing view permission for this target; granted by roles: viewer, operator, developer, admin",
            ),
            expected_after: Ok(SUPPORT_ROLE),
        },
        ProjectRoleTestCase {
            description: "PostgreSQL location listings need view on every node",
            backend: Backend::Postgres,
            expected_before: Err(
                "missing view permission for this target; granted by roles: viewer, operator, developer, admin",
            ),
            expected_after: Ok(SUPPORT_ROLE),
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let roles = role_fixture(store).await;
            assert_eq!(
                member_listings(store, &roles).await,
                vec![test_case.expected_before.map(|_| ()).map_err(str::to_owned); 3],
                "{}: catalog, statistics and runs are denied, not filtered",
                test_case.description
            );
            publish_support_role(
                store,
                roles.location_id,
                (
                    2,
                    json!([orders_grant(
                        json!(["view"]),
                        &["customers", "inventory", "orders", "products"]
                    )]),
                ),
            )
            .await;
            assert_eq!(
                member_listings(store, &roles).await,
                vec![test_case.expected_after.map(|_| ()).map_err(str::to_owned); 3],
                "{}: full coverage allows every listing",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_role_removed_from_code_when_its_assignment_remains_then_it_grants_nothing() {
    let test_cases = [
        ProjectRoleTestCase {
            description: "SQLite stale assignment grants nothing",
            backend: Backend::Sqlite,
            expected_before: Ok(SUPPORT_ROLE),
            expected_after: Err(
                "missing run.adhoc permission for this target; granted by roles: developer, admin",
            ),
        },
        ProjectRoleTestCase {
            description: "PostgreSQL stale assignment grants nothing",
            backend: Backend::Postgres,
            expected_before: Ok(SUPPORT_ROLE),
            expected_after: Err(
                "missing run.adhoc permission for this target; granted by roles: developer, admin",
            ),
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let roles = role_fixture(store).await;
            publish_support_role(
                store,
                roles.location_id,
                (2, developer_grants("tag:orders", &["orders"])),
            )
            .await;
            let adhoc = (Action::RunAdhoc, ["orders"].as_slice());
            assert_eq!(
                authorize_member(store, &roles, adhoc)
                    .await
                    .as_deref()
                    .map_err(String::as_str),
                test_case.expected_before,
                "{}: the published role grants ad-hoc runs",
                test_case.description
            );
            let mut input = snapshot(roles.location_id);
            input.generation = 3;
            input.documents.insert("roles".into(), json!({}));
            publish_snapshot(store, &input)
                .await
                .expect("publish without roles");
            assert_eq!(
                authorize_member(store, &roles, adhoc)
                    .await
                    .as_deref()
                    .map_err(String::as_str),
                test_case.expected_after,
                "{}: the removed role's assignment grants nothing on nodes",
                test_case.description
            );
            assert_eq!(
                authorize_member(store, &roles, (Action::View, &[]))
                    .await
                    .as_deref()
                    .map_err(String::as_str),
                Err(
                    "missing view permission for this target; granted by roles: viewer, operator, developer, admin"
                ),
                "{}: nor location-wide",
                test_case.description
            );
            assert_eq!(
                role_changes(store).await.last(),
                Some(&(3, "removed".to_owned())),
                "{}: the removal enters the change feed",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_two_custom_roles_when_each_covers_part_of_a_run_then_their_union_authorizes_it() {
    let test_cases = [
        ProjectRoleTestCase {
            description: "SQLite authorizes the union of two custom roles",
            backend: Backend::Sqlite,
            expected_before: Err(ADHOC_DENIED),
            expected_after: Ok("orders_returns+orders_support"),
        },
        ProjectRoleTestCase {
            description: "PostgreSQL authorizes the union of two custom roles",
            backend: Backend::Postgres,
            expected_before: Err(ADHOC_DENIED),
            expected_after: Ok("orders_returns+orders_support"),
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let roles = role_fixture(store).await;
            let mut input = snapshot(roles.location_id);
            input.generation = 2;
            input.documents.insert(
                "roles".into(),
                json!({
                    SUPPORT_ROLE: {"description": "Answer order questions", "grants": developer_grants("tag:orders", &["orders"])},
                    "orders_returns": {"description": "Handle returns", "grants": developer_grants("tag:returns", &["customers"])},
                }),
            );
            publish_snapshot(store, &input)
                .await
                .expect("publish roles");
            let adhoc = (Action::RunAdhoc, ["customers", "orders"].as_slice());
            assert_eq!(
                authorize_member(store, &roles, adhoc)
                    .await
                    .as_deref()
                    .map_err(String::as_str),
                test_case.expected_before,
                "{}: one role alone does not cover the run",
                test_case.description
            );
            assign(
                store,
                (&roles.context, &roles.administrator),
                RoleAssignmentRequest {
                    principal_id: roles.member_id,
                    role: RoleKey::Custom("orders_returns".into()),
                    location_id: Some(roles.location_id),
                    target: None,
                    revoke: false,
                },
            )
            .await;
            assert_eq!(
                authorize_member(store, &roles, adhoc)
                    .await
                    .as_deref()
                    .map_err(String::as_str),
                test_case.expected_after,
                "{}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_custom_roles_on_different_nodes_when_a_member_is_refused_one_then_only_the_roles_covering_it_are_named()
 {
    let test_cases = [
        RefusalRolesTestCase {
            description: "SQLite names the one custom role covering the refused node",
            backend: Backend::Sqlite,
            viewed_nodes: &["customers", "inventory", "orders", "products"],
            refused_node: "customers",
            expected_refusal: "missing run.adhoc permission for this target; granted by roles: developer, admin, orders_returns",
        },
        RefusalRolesTestCase {
            description: "PostgreSQL names the one custom role covering the refused node",
            backend: Backend::Postgres,
            viewed_nodes: &["customers", "inventory", "orders", "products"],
            refused_node: "customers",
            expected_refusal: "missing run.adhoc permission for this target; granted by roles: developer, admin, orders_returns",
        },
        RefusalRolesTestCase {
            description: "SQLite names only built-in roles for a node no custom role covers",
            backend: Backend::Sqlite,
            viewed_nodes: &["customers", "inventory", "orders", "products"],
            refused_node: "inventory",
            expected_refusal: "missing run.adhoc permission for this target; granted by roles: developer, admin",
        },
        RefusalRolesTestCase {
            description: "SQLite names no custom role to a member who can view only part of the location",
            backend: Backend::Sqlite,
            viewed_nodes: &["orders"],
            refused_node: "customers",
            expected_refusal: "missing run.adhoc permission for this target; granted by roles: developer, admin",
        },
        RefusalRolesTestCase {
            description: "SQLite names no custom role to a member who can't view the location",
            backend: Backend::Sqlite,
            viewed_nodes: &[],
            refused_node: "customers",
            expected_refusal: "missing run.adhoc permission for this target; granted by roles: developer, admin",
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let roles = role_fixture(store).await;
            let mut input = snapshot(roles.location_id);
            input.generation = 2;
            input.documents.insert(
                "roles".into(),
                json!({
                    SUPPORT_ROLE: {"description": "Answer order questions", "grants": [orders_grant(json!(["run.adhoc"]), &["orders"]), orders_grant(json!(["view"]), test_case.viewed_nodes)]},
                    "orders_returns": {"description": "Handle returns", "grants": developer_grants("tag:returns", &["customers"])},
                }),
            );
            publish_snapshot(store, &input)
                .await
                .expect("publish roles");
            assert_eq!(
                authorize_member(
                    store,
                    &roles,
                    (Action::RunAdhoc, [test_case.refused_node].as_slice())
                )
                .await,
                Err(test_case.expected_refusal.to_string()),
                "{}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_roles_file_when_compiled_then_selectors_resolve_and_empty_grants_warn() {
    let roles = r#"
[roles.orders_support]
description = "Answer order questions"
[[roles.orders_support.grants]]
nodes = ["tag:orders"]
permissions = ["view.sql", "run.adhoc"]
[[roles.orders_support.grants]]
nodes = ["tag:orders,tag:refunds"]
permissions = ["view.evidence"]
"#;
    let test_cases = [
        RolesFileTestCase {
            description: "resolved grants and a warning for the empty intersection",
            text: roles,
            expected_compiled: Ok((
                json!({"orders_support": {"description": "Answer order questions", "grants": [
                    {"nodes": ["tag:orders"], "permissions": ["view.sql", "run.adhoc"],
                        "resolved_nodes": {"tag:orders": ["model:orders", "model:returns"]}},
                    {"nodes": ["tag:orders,tag:refunds"], "permissions": ["view.evidence"],
                        "resolved_nodes": {"tag:orders,tag:refunds": []}},
                ]}}),
                vec![
                    "role orders_support grant 2 selects no nodes (tag:orders,tag:refunds); it grants nothing in this snapshot",
                ],
            )),
        },
        RolesFileTestCase {
            description: "an administrative permission is never granted from code",
            text: "[roles.orders_support]\ndescription = \"Answer order questions\"\n[[roles.orders_support.grants]]\nnodes = [\"tag:orders\"]\npermissions = [\"role.assign\"]\n",
            expected_compiled: Err(
                "roles.toml: invalid control-plane data: role orders_support needs a description, a key that is not a built-in role, and grants of node selectors with only non-administrative permissions",
            ),
        },
        RolesFileTestCase {
            description: "a selector the project rejects fails publication",
            text: "[roles.orders_support]\ndescription = \"Answer order questions\"\n[[roles.orders_support.grants]]\nnodes = [\"tag:unknown\"]\npermissions = [\"view.sql\"]\n",
            expected_compiled: Err(
                "roles.toml: role orders_support selector 'tag:unknown': no models found with tag 'unknown'",
            ),
        },
    ];
    let catalog: BTreeMap<&str, Result<Vec<&str>, &str>> = BTreeMap::from([
        ("tag:orders", Ok(vec!["model:orders", "model:returns"])),
        ("tag:orders,tag:refunds", Ok(vec![])),
        ("tag:unknown", Err("no models found with tag 'unknown'")),
    ]);
    let resolve = |selector: &str| {
        catalog[selector]
            .clone()
            .map(|keys| keys.into_iter().map(str::to_owned).collect::<BTreeSet<_>>())
            .map_err(str::to_owned)
    };
    for test_case in test_cases {
        let compiled = compile_roles(test_case.text, resolve);
        assert_eq!(
            compiled
                .as_ref()
                .map(|(document, warnings)| (
                    document.clone(),
                    warnings.iter().map(String::as_str).collect::<Vec<_>>()
                ))
                .map_err(String::as_str),
            test_case.expected_compiled,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_discovered_sets_when_a_person_reads_them_back_then_they_see_only_the_nodes_their_role_views_and_those_nodes_sets()
 {
    let test_cases = [
        DiscoveredViewTestCase {
            description: "SQLite: a role viewing one discovered node sees that node and its set",
            backend: Backend::Sqlite,
            viewed_nodes: &["asset:load_orders[eu]"],
            reader: |roles| roles.member_id,
            expected_sets: vec![("order_regions", vec!["asset:load_orders[eu]"])],
        },
        DiscoveredViewTestCase {
            description: "PostgreSQL: a role viewing one discovered node sees that node and its set",
            backend: Backend::Postgres,
            viewed_nodes: &["asset:load_orders[eu]"],
            reader: |roles| roles.member_id,
            expected_sets: vec![("order_regions", vec!["asset:load_orders[eu]"])],
        },
        DiscoveredViewTestCase {
            description: "SQLite: a role viewing only a node outside every set sees no set",
            backend: Backend::Sqlite,
            viewed_nodes: &["orders"],
            reader: |roles| roles.member_id,
            expected_sets: vec![],
        },
        DiscoveredViewTestCase {
            description: "PostgreSQL: a role viewing only a node outside every set sees no set",
            backend: Backend::Postgres,
            viewed_nodes: &["orders"],
            reader: |roles| roles.member_id,
            expected_sets: vec![],
        },
        DiscoveredViewTestCase {
            description: "SQLite: an administrator sees the set and every node",
            backend: Backend::Sqlite,
            viewed_nodes: &["orders"],
            reader: |roles| roles.administrator.identity.principal_id,
            expected_sets: vec![(
                "order_regions",
                vec!["asset:load_orders[eu]", "asset:load_orders[us]"],
            )],
        },
        DiscoveredViewTestCase {
            description: "PostgreSQL: an administrator sees the set and every node",
            backend: Backend::Postgres,
            viewed_nodes: &["orders"],
            reader: |roles| roles.administrator.identity.principal_id,
            expected_sets: vec![(
                "order_regions",
                vec!["asset:load_orders[eu]", "asset:load_orders[us]"],
            )],
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let roles = role_fixture(store).await;
            let mut input = snapshot(roles.location_id);
            input.generation = 2;
            input.documents.insert(
                "roles".into(),
                json!({SUPPORT_ROLE: {"description": "Answer order questions",
                    "grants": [orders_grant(json!(["view"]), test_case.viewed_nodes)]}}),
            );
            input.documents.insert(
                "discovered".into(),
                json!({"order_regions": {"status": "ok", "digest": "d-1",
                    "result": {"items": [{"id": "eu", "depends_on": [], "args": {"region": "eu"}},
                        {"id": "us", "depends_on": [], "args": {"region": "us"}}],
                        "tags": {}}}}),
            );
            for item in ["asset:load_orders[eu]", "asset:load_orders[us]"] {
                input.nodes.insert(
                    item.into(),
                    SnapshotNode {
                        kind: "asset".into(),
                        definition: json!({}),
                        raw_sql: None,
                        compiled_sql: None,
                        python_source: None,
                    },
                );
            }
            input.documents.insert(
                "discovered_assets".into(),
                json!({"order_regions": ["load_orders"]}),
            );
            publish_snapshot(store, &input).await.expect("publish");
            let principal = (test_case.reader)(&roles);
            let readback = read_person_discovered::<Action>(
                store,
                (&roles.context, Some(principal)),
                (roles.location_id, "development"),
                DefaultRole::None,
            )
            .await
            .expect("the person may read the sets back")
            .expect("published");
            let seen: Vec<(String, Vec<String>)> = readback
                .sets
                .into_iter()
                .map(|set| {
                    (
                        set.name,
                        set.nodes.into_iter().map(|node| node.key).collect(),
                    )
                })
                .collect();
            assert_eq!(
                seen,
                test_case
                    .expected_sets
                    .iter()
                    .map(|(name, nodes)| (
                        (*name).to_owned(),
                        nodes
                            .iter()
                            .map(|node| (*node).to_owned())
                            .collect::<Vec<_>>()
                    ))
                    .collect::<Vec<_>>(),
                "{}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
