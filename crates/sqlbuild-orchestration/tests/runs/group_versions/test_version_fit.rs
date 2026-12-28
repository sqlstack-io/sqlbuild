//! A group member starts on the newest published version that can still serve it unless its group pins one, marks the inputs an earlier member built on an older version that changed since, and its group run records each version it passed over.

use crate::authorization::models::Action;
use crate::runs::models::SqlRunHost;
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use std::collections::BTreeMap;

use uuid::Uuid;

use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::platform::tests::helpers::deliver_all;
use crate::platform::types::PlatformEvent;
use crate::runs::main::listings::list_runs::list_runs;
use crate::runs::models::RunRecord;
use crate::runs::tests::group_versions::test_types::{
    GroupVersionTestCase, MovedMemberTestCase, SkippedVersionTestCase,
};
use crate::runs::tests::helpers::{
    group_actor, group_after_staging, group_version_case, republish_customers,
};
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_auth::access::main::people::bootstrap_user::bootstrap_user;
use dagnet_auth::access::models::BuiltinRole;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::groups::models::VersionPolicy;
use dagnet_server::runs::main::lifecycle::list_run_nodes::list_run_nodes;
use dagnet_server::runs::main::person::read_person_run_events::read_person_run_events;

const MEMBER_REMOVED: &[(i64, &str, &str)] =
    &[(3, "member_removed", "removes marts_job from the group")];
const MEMBER_REMOVED_LOG: &[(&str, &str, &str)] = &[
    (
        "run_version_skipped",
        "warning",
        "marts_job skipped version 3, which removes marts_job from the group",
    ),
    (
        "run_member_newer_version",
        "info",
        "marts_job starts on version 2, newer than the job group's version 1",
    ),
];
const DATABASE_FILE_CHANGED: &[(i64, &str, &str)] = &[(
    3,
    "database_file_changed",
    "moves the target to another database file",
)];
const DATABASE_FILE_CHANGED_LOG: &[(&str, &str, &str)] = &[
    (
        "run_version_skipped",
        "warning",
        "marts_job skipped version 3, which moves the target to another database file",
    ),
    (
        "run_member_newer_version",
        "info",
        "marts_job starts on version 2, newer than the job group's version 1",
    ),
];
const ACCESS_DENIED: &[(i64, &str, &str)] = &[(
    3,
    "access_denied",
    "makes marts_job need access the person who started the group doesn't have",
)];
const ACCESS_DENIED_LOG: &[(&str, &str, &str)] = &[
    (
        "run_version_skipped",
        "warning",
        "marts_job skipped version 3, which makes marts_job need access the person who started the group doesn't have",
    ),
    (
        "run_member_newer_version",
        "info",
        "marts_job starts on version 2, newer than the job group's version 1",
    ),
];
const GROUP_CHANGED: &[(i64, &str, &str)] = &[(
    3,
    "group_changed",
    "changes the job group's members or their order",
)];
const GROUP_CHANGED_LOG: &[(&str, &str, &str)] = &[
    (
        "run_version_skipped",
        "warning",
        "marts_job skipped version 3, which changes the job group's members or their order",
    ),
    (
        "run_member_newer_version",
        "info",
        "marts_job starts on version 2, newer than the job group's version 1",
    ),
];

#[test]
fn given_a_new_version_published_mid_group_run_when_a_later_member_starts_then_it_runs_the_newest_and_marks_stale_inputs_unless_pinned()
 {
    let test_cases = [
        GroupVersionTestCase {
            description: "SQLite newest version",
            backend: Backend::Sqlite,
            pin_version: false,
            expected_policy: VersionPolicy::Newest,
            expected_generation: 2,
            expected_stale_reads: &[("customers", 1, 2, true)],
        },
        GroupVersionTestCase {
            description: "PostgreSQL newest version",
            backend: Backend::Postgres,
            pin_version: false,
            expected_policy: VersionPolicy::Newest,
            expected_generation: 2,
            expected_stale_reads: &[("customers", 1, 2, true)],
        },
        GroupVersionTestCase {
            description: "SQLite pinned version",
            backend: Backend::Sqlite,
            pin_version: true,
            expected_policy: VersionPolicy::Pinned,
            expected_generation: 1,
            expected_stale_reads: &[],
        },
        GroupVersionTestCase {
            description: "PostgreSQL pinned version",
            backend: Backend::Postgres,
            pin_version: true,
            expected_policy: VersionPolicy::Pinned,
            expected_generation: 1,
            expected_stale_reads: &[],
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let location: Uuid = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            let (mut input, group, first, lease) =
                group_after_staging(store, location, (test_case.pin_version, "test-operator"))
                    .await;
            republish_customers(store, &mut input, 2).await;
            let scope = (location, "development");
            let second = claim_next_run::<SqlRunHost>(store, &lease, &BTreeMap::new(), Some(scope))
                .await
                .expect("claim marts")
                .expect("marts ready");
            let runs: Vec<RunRecord> = list_runs(store, scope, 20).await.expect("runs").runs;
            let record = |run_id: Uuid| -> &RunRecord {
                runs.iter()
                    .find(|record| record.run_id == run_id)
                    .expect("listed run")
            };
            let marts: &RunRecord = record(second.request.run_id);
            assert_eq!(
                (
                    record(group).version_policy,
                    record(first.request.run_id).version_policy,
                    marts.snapshot_generation,
                ),
                (
                    Some(test_case.expected_policy),
                    None,
                    Some(test_case.expected_generation)
                ),
                "{}: the group's policy is listed with it, and marts starts on the expected version",
                test_case.description
            );
            let stale: Vec<(&str, i64, i64, bool)> = marts
                .stale_reads
                .iter()
                .map(|read| {
                    (
                        read.node_key.as_str(),
                        read.built_on_generation,
                        read.changed_in_generation,
                        read.built_by_run_id == first.request.run_id,
                    )
                })
                .collect();
            assert_eq!(
                (
                    stale.as_slice(),
                    second.request.stale_reads == marts.stale_reads
                ),
                (test_case.expected_stale_reads, true),
                "{}: marts marks customers, built on the older version, only when it runs the newer one",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_version_that_cant_serve_a_member_when_that_member_starts_then_it_runs_the_newest_version_that_fits_and_the_group_warns()
 {
    let test_cases = [
        SkippedVersionTestCase {
            description: "SQLite, version 3 drops marts_job from the group",
            backend: Backend::Sqlite,
            version_three: &[("groups", "groups_without_marts")],
            node_deps: &[],
            starter: None,
            expected_generation: 2,
            expected_skipped: MEMBER_REMOVED,
            expected_log: MEMBER_REMOVED_LOG,
        },
        SkippedVersionTestCase {
            description: "SQLite, version 3 adds an inventory job the group's marts job waits on",
            backend: Backend::Sqlite,
            version_three: &[
                ("jobs", "jobs_with_inventory"),
                ("groups", "groups_with_inventory"),
            ],
            node_deps: &[("orders", &["customers", "inventory"])],
            starter: None,
            expected_generation: 2,
            expected_skipped: GROUP_CHANGED,
            expected_log: GROUP_CHANGED_LOG,
        },
        SkippedVersionTestCase {
            description: "SQLite, version 3 reverses the order of the group's jobs",
            backend: Backend::Sqlite,
            version_three: &[("groups", "groups_reversed")],
            node_deps: &[("orders", &[]), ("customers", &["orders"])],
            starter: None,
            expected_generation: 2,
            expected_skipped: GROUP_CHANGED,
            expected_log: GROUP_CHANGED_LOG,
        },
        SkippedVersionTestCase {
            description: "SQLite, version 3 makes marts_job rebuild in full, which the operator who started the group may not do",
            backend: Backend::Sqlite,
            version_three: &[("jobs", "jobs_with_full_refresh")],
            node_deps: &[],
            starter: Some(BuiltinRole::Operator),
            expected_generation: 2,
            expected_skipped: ACCESS_DENIED,
            expected_log: ACCESS_DENIED_LOG,
        },
        SkippedVersionTestCase {
            description: "SQLite, version 3 moves the target onto a local database file",
            backend: Backend::Sqlite,
            version_three: &[("connection", "connection_on_file")],
            node_deps: &[],
            starter: None,
            expected_generation: 2,
            expected_skipped: DATABASE_FILE_CHANGED,
            expected_log: DATABASE_FILE_CHANGED_LOG,
        },
        SkippedVersionTestCase {
            description: "PostgreSQL, version 3 drops marts_job from the group",
            backend: Backend::Postgres,
            version_three: &[("groups", "groups_without_marts")],
            node_deps: &[],
            starter: None,
            expected_generation: 2,
            expected_skipped: MEMBER_REMOVED,
            expected_log: MEMBER_REMOVED_LOG,
        },
        SkippedVersionTestCase {
            description: "PostgreSQL, version 3 adds an inventory job the group's marts job waits on",
            backend: Backend::Postgres,
            version_three: &[
                ("jobs", "jobs_with_inventory"),
                ("groups", "groups_with_inventory"),
            ],
            node_deps: &[("orders", &["customers", "inventory"])],
            starter: None,
            expected_generation: 2,
            expected_skipped: GROUP_CHANGED,
            expected_log: GROUP_CHANGED_LOG,
        },
        SkippedVersionTestCase {
            description: "PostgreSQL, version 3 reverses the order of the group's jobs",
            backend: Backend::Postgres,
            version_three: &[("groups", "groups_reversed")],
            node_deps: &[("orders", &[]), ("customers", &["orders"])],
            starter: None,
            expected_generation: 2,
            expected_skipped: GROUP_CHANGED,
            expected_log: GROUP_CHANGED_LOG,
        },
        SkippedVersionTestCase {
            description: "PostgreSQL, version 3 makes marts_job rebuild in full, which the operator who started the group may not do",
            backend: Backend::Postgres,
            version_three: &[("jobs", "jobs_with_full_refresh")],
            node_deps: &[],
            starter: Some(BuiltinRole::Operator),
            expected_generation: 2,
            expected_skipped: ACCESS_DENIED,
            expected_log: ACCESS_DENIED_LOG,
        },
        SkippedVersionTestCase {
            description: "PostgreSQL, version 3 moves the target onto a local database file",
            backend: Backend::Postgres,
            version_three: &[("connection", "connection_on_file")],
            node_deps: &[],
            starter: None,
            expected_generation: 2,
            expected_skipped: DATABASE_FILE_CHANGED,
            expected_log: DATABASE_FILE_CHANGED_LOG,
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let location: Uuid = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            let context = AuditContext {
                actor: "test-operator".into(),
                granting_role: "control-store-owner".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            let admin = bootstrap_user(store, &context, "orders-admin")
                .await
                .expect("administrator");
            let actor = group_actor(store, (&context, admin), test_case.starter).await;
            let (mut input, group, _, lease) =
                group_after_staging(store, location, (false, &actor)).await;
            republish_customers(store, &mut input, 2).await;
            input.generation = 3;
            for (document, entry) in test_case.version_three {
                input
                    .documents
                    .insert((*document).into(), group_version_case()[*entry].clone());
            }
            for (node, upstream) in test_case.node_deps {
                input
                    .nodes
                    .get_mut(*node)
                    .expect("published node")
                    .definition["deps"] = serde_json::json!(upstream);
            }
            publish_snapshot(store, &input)
                .await
                .expect("publish version 3");
            let scope = (location, "development");
            let marts = claim_next_run::<SqlRunHost>(store, &lease, &BTreeMap::new(), Some(scope))
                .await
                .expect("claim marts")
                .expect("marts ready");
            let runs: Vec<RunRecord> = list_runs(store, scope, 20).await.expect("runs").runs;
            let record = |run_id: Uuid| -> &RunRecord {
                runs.iter()
                    .find(|record| record.run_id == run_id)
                    .expect("listed run")
            };
            let skipped: Vec<(i64, &str, &str)> = record(group)
                .skipped_versions
                .iter()
                .map(|skip| {
                    (
                        skip.generation,
                        skip.reason_code.as_str(),
                        skip.message.as_str(),
                    )
                })
                .collect();
            assert_eq!(
                (
                    record(marts.request.run_id).snapshot_generation,
                    skipped.as_slice(),
                    record(marts.request.run_id).skipped_versions.is_empty(),
                ),
                (
                    Some(test_case.expected_generation),
                    test_case.expected_skipped,
                    true
                ),
                "{}: marts passes over version 3, which can't serve it, and runs version 2; the group records the skip",
                test_case.description
            );
            assert!(
                record(group)
                    .skipped_versions
                    .iter()
                    .all(|skip| skip.job_key == "marts_job"),
                "{}: each skip names the job that passed over it",
                test_case.description
            );
            let events = read_person_run_events::<Action, SqlRunHost>(
                store,
                (&context, admin),
                ((location, "development", group), (0, 1000, &[])),
                DefaultRole::None,
            )
            .await
            .expect("events")
            .expect("group run");
            let versions: Vec<(&str, &str, &str)> = events
                .iter()
                .filter(|event| event.event_type.contains("version"))
                .map(|event| {
                    (
                        event.event_type.as_str(),
                        event.severity.as_deref().unwrap_or_default(),
                        event.message.as_deref().unwrap_or_default(),
                    )
                })
                .collect();
            assert_eq!(
                versions.as_slice(),
                test_case.expected_log,
                "{}: the group run's log warns about the skip and notes the newer version",
                test_case.description
            );
            let alerts: Vec<PlatformEvent> = deliver_all(store)
                .await
                .into_iter()
                .map(|envelope| envelope.payload.platform)
                .filter(|event| matches!(event, PlatformEvent::VersionSkipped { .. }))
                .collect();
            let [(skipped_generation, reason_code, message)] = test_case.expected_skipped else {
                panic!("{}: one skip per case", test_case.description);
            };
            assert_eq!(
                alerts,
                vec![PlatformEvent::VersionSkipped {
                    location_id: location,
                    target: "development".into(),
                    job_group_run_id: group,
                    run_id: marts.request.run_id,
                    job_key: "marts_job".into(),
                    skipped_generation: *skipped_generation,
                    started_generation: test_case.expected_generation,
                    reason_code: (*reason_code).into(),
                    message: (*message).into(),
                }],
                "{}: a platform webhook receives the skip once, so a fix that didn't land alerts though nothing failed",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_newer_version_that_widens_a_member_when_it_starts_then_it_moves_and_builds_what_the_version_adds()
 {
    let test_cases = [
        MovedMemberTestCase {
            description: "SQLite, version 2 adds products to marts_job",
            backend: Backend::Sqlite,
            version_two: &[
                ("jobs", "jobs_with_products"),
                ("groups", "groups_with_products"),
            ],
            starter: None,
            expected_selection: &["orders", "products"],
            expected_write_set: &["orders", "products"],
        },
        MovedMemberTestCase {
            description: "SQLite, version 2 makes marts_job rebuild in full, which the administrator who started the group may do",
            backend: Backend::Sqlite,
            version_two: &[("jobs", "jobs_with_full_refresh")],
            starter: Some(BuiltinRole::Admin),
            expected_selection: &["orders"],
            expected_write_set: &["orders"],
        },
        MovedMemberTestCase {
            description: "PostgreSQL, version 2 adds products to marts_job",
            backend: Backend::Postgres,
            version_two: &[
                ("jobs", "jobs_with_products"),
                ("groups", "groups_with_products"),
            ],
            starter: None,
            expected_selection: &["orders", "products"],
            expected_write_set: &["orders", "products"],
        },
        MovedMemberTestCase {
            description: "PostgreSQL, version 2 makes marts_job rebuild in full, which the administrator who started the group may do",
            backend: Backend::Postgres,
            version_two: &[("jobs", "jobs_with_full_refresh")],
            starter: Some(BuiltinRole::Admin),
            expected_selection: &["orders"],
            expected_write_set: &["orders"],
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let location: Uuid = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            let context = AuditContext {
                actor: "test-operator".into(),
                granting_role: "control-store-owner".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            let admin = bootstrap_user(store, &context, "orders-admin")
                .await
                .expect("administrator");
            let actor = group_actor(store, (&context, admin), test_case.starter).await;
            let (mut input, group, _, lease) =
                group_after_staging(store, location, (false, &actor)).await;
            input.generation = 2;
            for (document, entry) in test_case.version_two {
                input
                    .documents
                    .insert((*document).into(), group_version_case()[*entry].clone());
            }
            publish_snapshot(store, &input)
                .await
                .expect("publish version 2");
            let scope = (location, "development");
            let marts = claim_next_run::<SqlRunHost>(store, &lease, &BTreeMap::new(), Some(scope))
                .await
                .expect("claim marts")
                .expect("marts ready");
            let runs: Vec<RunRecord> = list_runs(store, scope, 20).await.expect("runs").runs;
            let record = |run_id: Uuid| -> &RunRecord {
                runs.iter()
                    .find(|record| record.run_id == run_id)
                    .expect("listed run")
            };
            let nodes: Vec<String> = list_run_nodes::<SqlRunHost>(store, marts.request.run_id)
                .await
                .expect("marts nodes")
                .into_iter()
                .map(|node| node.node_key)
                .collect();
            let selection: Vec<&str> = marts.request.selection.iter().map(String::as_str).collect();
            let write_set: Vec<&str> = marts.request.write_set.iter().map(String::as_str).collect();
            assert_eq!(
                (
                    record(marts.request.run_id).snapshot_generation,
                    selection.as_slice(),
                    write_set.as_slice(),
                    record(group).skipped_versions.is_empty(),
                ),
                (
                    Some(2),
                    test_case.expected_selection,
                    test_case.expected_write_set,
                    true
                ),
                "{}: marts moves to version 2 and selects and writes what that version gives its job",
                test_case.description
            );
            assert_eq!(
                nodes, test_case.expected_selection,
                "{}: marts lists a node for each one it now builds",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
