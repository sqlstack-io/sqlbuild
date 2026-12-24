//! A group member's `not_before` holds it until a time of day, and `wait_for = { exclude }` lets it start without waiting for an upstream member, whose state it records when it starts.

use crate::authorization::models::Action;
use crate::runs::models::SqlRunHost;
use std::collections::BTreeMap;

use serde_json::json;
use uuid::Uuid;

use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::tests::claim_helpers::{
    claim_members, clock, finish, publish_group_setting, queue_start_by_group, queued_not_before,
};
use crate::runs::tests::retry_helpers::{claim_ready, start_group_case, view_only};
use crate::runs::tests::test_types::{
    MemberSettingTestCase, NotBeforeTestCase, NotBeforeUpstreamTestCase, NotWaitedForTestCase,
};
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::group_outcomes::models::NotWaitedFor;
use dagnet_server::groups::models::RunStatus;
use dagnet_server::runs::main::execution::advance_groups::advance_groups;
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use dagnet_server::runs::main::person::list_person_run_family::list_person_run_family;
use dagnet_server::runs::models::RunOutcome;
use dagnet_server::runs::models::{NodeOutcome, RunOrigin};

#[test]
fn given_a_member_with_not_before_when_the_scheduler_claims_then_it_waits_for_that_time_only_in_runs_no_person_started()
 {
    let test_cases = [
        NotBeforeTestCase {
            description: "SQLite: a scheduled run waits for a time still ahead",
            backend: Backend::Sqlite,
            origin: RunOrigin::Schedule,
            rerun: None,
            due_minutes_ago: 30,
            not_before_minutes_from_now: 30,
            expected_claimed: vec![],
            expected_due_in_hours: Some((0, 1)),
        },
        NotBeforeTestCase {
            description: "SQLite: a scheduled run starts the member once the time has passed",
            backend: Backend::Sqlite,
            origin: RunOrigin::Schedule,
            rerun: None,
            due_minutes_ago: 90,
            not_before_minutes_from_now: -30,
            expected_claimed: vec!["staging_job"],
            expected_due_in_hours: None,
        },
        NotBeforeTestCase {
            description: "SQLite: a time of day earlier than the run's due time means the next day",
            backend: Backend::Sqlite,
            origin: RunOrigin::Schedule,
            rerun: None,
            due_minutes_ago: 30,
            not_before_minutes_from_now: -60,
            expected_claimed: vec![],
            expected_due_in_hours: Some((22, 24)),
        },
        NotBeforeTestCase {
            description: "SQLite: a sensor's run waits too",
            backend: Backend::Sqlite,
            origin: RunOrigin::Sensor,
            rerun: None,
            due_minutes_ago: 30,
            not_before_minutes_from_now: 30,
            expected_claimed: vec![],
            expected_due_in_hours: Some((0, 1)),
        },
        NotBeforeTestCase {
            description: "SQLite: a run a person started doesn't wait",
            backend: Backend::Sqlite,
            origin: RunOrigin::Manual,
            rerun: None,
            due_minutes_ago: 30,
            not_before_minutes_from_now: 30,
            expected_claimed: vec!["staging_job"],
            expected_due_in_hours: None,
        },
        NotBeforeTestCase {
            description: "SQLite: an automatic retry of a scheduled run still waits",
            backend: Backend::Sqlite,
            origin: RunOrigin::Schedule,
            rerun: Some(true),
            due_minutes_ago: 30,
            not_before_minutes_from_now: 30,
            expected_claimed: vec![],
            expected_due_in_hours: Some((0, 1)),
        },
        NotBeforeTestCase {
            description: "SQLite: a person's rerun of a scheduled run doesn't wait",
            backend: Backend::Sqlite,
            origin: RunOrigin::Schedule,
            rerun: Some(false),
            due_minutes_ago: 30,
            not_before_minutes_from_now: 30,
            expected_claimed: vec!["staging_job"],
            expected_due_in_hours: None,
        },
        NotBeforeTestCase {
            description: "PostgreSQL: a scheduled run waits for a time still ahead",
            backend: Backend::Postgres,
            origin: RunOrigin::Schedule,
            rerun: None,
            due_minutes_ago: 30,
            not_before_minutes_from_now: 30,
            expected_claimed: vec![],
            expected_due_in_hours: Some((0, 1)),
        },
        NotBeforeTestCase {
            description: "PostgreSQL: a time of day earlier than the run's due time means the next day",
            backend: Backend::Postgres,
            origin: RunOrigin::Schedule,
            rerun: None,
            due_minutes_ago: 30,
            not_before_minutes_from_now: -60,
            expected_claimed: vec![],
            expected_due_in_hours: Some((22, 24)),
        },
    ];
    for test_case in test_cases {
        run(async {
            let fixture = open_test_store(test_case.backend)
                .await
                .expect("required backend");
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let location = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            let time = clock(test_case.not_before_minutes_from_now);
            publish_group_setting(
                store,
                location,
                (
                    "not_before",
                    "staging_job",
                    &json!({"time": time, "timezone": "UTC"}),
                ),
            )
            .await
            .expect("publish");
            let group = queue_start_by_group(
                store,
                location,
                (test_case.origin, test_case.due_minutes_ago, test_case.rerun),
            )
            .await;
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            advance_groups::<SqlRunHost>(
                store,
                &lease,
                (&BTreeMap::new(), (location, "development")),
            )
            .await
            .expect("start group");
            assert_eq!(
                claim_members(store, &lease, (location, group)).await,
                test_case.expected_claimed,
                "{}: marts_job and inventory_job read from staging_job and wait for it",
                test_case.description
            );
            let waits = queued_not_before(store, location, "staging_job").await;
            assert_eq!(
                waits
                    .iter()
                    .map(|(time, timezone, _)| (time.as_str(), timezone.as_str()))
                    .collect::<Vec<_>>(),
                test_case
                    .expected_due_in_hours
                    .map(|_| (time.as_str(), "UTC"))
                    .into_iter()
                    .collect::<Vec<_>>(),
                "{}: a waiting member shows the time and zone it waits for",
                test_case.description
            );
            for ((_, _, minutes), (from, to)) in waits.iter().zip(test_case.expected_due_in_hours) {
                assert!(
                    (from * 60..=to * 60).contains(minutes),
                    "{}: due in {minutes} minutes, expected {from} to {to} hours",
                    test_case.description
                );
            }
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_member_with_not_before_when_the_member_it_runs_after_fails_then_its_on_failure_applies_at_once()
 {
    let test_cases = [
        NotBeforeUpstreamTestCase {
            description: "SQLite: after a failed upstream, marts_job, under on_failure = run, starts before its time beside inventory_job",
            backend: Backend::Sqlite,
            staging: (NodeOutcome::Failed, RunOutcome::Failed),
            expected_claimed: vec!["inventory_job", "marts_job"],
        },
        NotBeforeUpstreamTestCase {
            description: "SQLite: after a successful upstream, marts_job waits for its time",
            backend: Backend::Sqlite,
            staging: (NodeOutcome::Success, RunOutcome::Success),
            expected_claimed: vec!["inventory_job"],
        },
        NotBeforeUpstreamTestCase {
            description: "PostgreSQL: after a successful upstream, marts_job waits for its time",
            backend: Backend::Postgres,
            staging: (NodeOutcome::Success, RunOutcome::Success),
            expected_claimed: vec!["inventory_job"],
        },
    ];
    for test_case in test_cases {
        run(async {
            let fixture = open_test_store(test_case.backend)
                .await
                .expect("required backend");
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let location = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            publish_group_setting(
                store,
                location,
                (
                    "not_before",
                    "marts_job",
                    &json!({"time": clock(30), "timezone": "UTC"}),
                ),
            )
            .await
            .expect("publish");
            let group =
                queue_start_by_group(store, location, (RunOrigin::Schedule, 30, None)).await;
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let (limits, scope) = (BTreeMap::new(), (location, "development"));
            advance_groups::<SqlRunHost>(store, &lease, (&limits, scope))
                .await
                .expect("start group");
            let staging = claim_next_run::<SqlRunHost>(store, &lease, &limits, Some(scope))
                .await
                .expect("claim")
                .expect("staging_job ready");
            finish(store, &staging, test_case.staging).await;
            advance_groups::<SqlRunHost>(store, &lease, (&limits, scope))
                .await
                .expect("advance once staging_job ends");
            assert_eq!(
                claim_members(store, &lease, (location, group)).await,
                test_case.expected_claimed,
                "{}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_member_that_excludes_an_upstream_member_when_it_starts_then_it_records_that_member_for_readers_of_the_location()
 {
    let test_cases = [
        NotWaitedForTestCase {
            description: "SQLite: orders_job starts after staging_job, however products_job ends",
            backend: Backend::Sqlite,
            expected_not_waited_for: ("products_job", RunStatus::Failed),
        },
        NotWaitedForTestCase {
            description: "PostgreSQL: orders_job starts after staging_job, however products_job ends",
            backend: Backend::Postgres,
            expected_not_waited_for: ("products_job", RunStatus::Failed),
        },
    ];
    for test_case in test_cases {
        run(async {
            let fixture = open_test_store(test_case.backend)
                .await
                .expect("required backend");
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let started =
                start_group_case(store, ("member_not_waited_for.json", false, view_only())).await;
            let scope = (started.location_id, "development");
            let mut first = claim_ready(store, &started).await;
            first.insert(
                started.staging.request.job_key.clone().unwrap_or_default(),
                started.staging.clone(),
            );
            assert_eq!(
                first.keys().map(String::as_str).collect::<Vec<_>>(),
                ["products_job", "staging_job"],
                "{}: orders_job waits for staging_job",
                test_case.description
            );
            let products = &first["products_job"];
            finish(store, products, (NodeOutcome::Failed, RunOutcome::Failed)).await;
            advance_groups::<SqlRunHost>(store, &started.lease, (&BTreeMap::new(), scope))
                .await
                .expect("advance once products_job fails");
            assert!(
                claim_ready(store, &started).await.is_empty(),
                "{}: orders_job still waits for staging_job, which it doesn't exclude",
                test_case.description
            );
            finish(
                store,
                &first["staging_job"],
                (NodeOutcome::Success, RunOutcome::Success),
            )
            .await;
            advance_groups::<SqlRunHost>(store, &started.lease, (&BTreeMap::new(), scope))
                .await
                .expect("advance once staging_job ends");
            let orders = claim_ready(store, &started)
                .await
                .remove("orders_job")
                .unwrap_or_else(|| {
                    panic!(
                        "{}: the failed products_job, excluded, doesn't hold orders_job back",
                        test_case.description
                    )
                });
            let read = |person: Uuid| {
                list_person_run_family::<Action, SqlRunHost>(
                    store,
                    (&started.context, person),
                    (
                        (started.location_id, "development", orders.request.run_id),
                        None,
                    ),
                    DefaultRole::None,
                )
            };
            let family = read(started.people.0)
                .await
                .expect("the administrator reads the run")
                .expect("orders_job's run");
            let recorded = family
                .runs
                .into_iter()
                .find(|run| run.run_id == orders.request.run_id)
                .expect("orders_job listed")
                .not_waited_for;
            assert_eq!(
                recorded,
                vec![NotWaitedFor {
                    job_key: test_case.expected_not_waited_for.0.into(),
                    run_id: Some(products.request.run_id),
                    status: Some(test_case.expected_not_waited_for.1),
                }],
                "{}: orders_job records how products_job stood when it started",
                test_case.description
            );
            assert!(
                read(started.people.1).await.is_err(),
                "{}: a person who may view only orders can't read the run, so never learns products_job's run or status",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_published_group_when_its_member_settings_cant_be_honoured_then_publication_is_refused() {
    let test_cases = [
        MemberSettingTestCase {
            description: "a member can't exclude a member it reads nothing from",
            setting: "not_waited_for",
            member: "marts_job",
            value: json!(["inventory_job"]),
            expected_published: false,
        },
        MemberSettingTestCase {
            description: "a member can't both wait for and exclude a member",
            setting: "not_waited_for",
            member: "marts_job",
            value: json!(["staging_job"]),
            expected_published: false,
        },
        MemberSettingTestCase {
            description: "a member can't exclude itself",
            setting: "not_waited_for",
            member: "marts_job",
            value: json!(["marts_job"]),
            expected_published: false,
        },
        MemberSettingTestCase {
            description: "a member can't exclude a job outside the group",
            setting: "not_waited_for",
            member: "marts_job",
            value: json!(["returns_job"]),
            expected_published: false,
        },
        MemberSettingTestCase {
            description: "a not_before needs a real time of day",
            setting: "not_before",
            member: "marts_job",
            value: json!({"time": "25:00", "timezone": "UTC"}),
            expected_published: false,
        },
        MemberSettingTestCase {
            description: "a not_before needs a known zone",
            setting: "not_before",
            member: "staging_job",
            value: json!({"time": "06:00", "timezone": "Mars/Olympus"}),
            expected_published: false,
        },
    ];
    for test_case in test_cases {
        run(async {
            let fixture = open_test_store(Backend::Sqlite)
                .await
                .expect("required backend");
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let location = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            let published = publish_group_setting(
                store,
                location,
                (test_case.setting, test_case.member, &test_case.value),
            )
            .await;
            assert_eq!(
                published.is_ok(),
                test_case.expected_published,
                "{}: {published:?}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
