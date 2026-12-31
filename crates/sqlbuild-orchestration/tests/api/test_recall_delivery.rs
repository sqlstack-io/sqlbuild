//! A location copies a finished server run's Recall, and the scheduler's decisions about it, into its target's store through its scoped reads, completely and repeatably.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{TimeDelta, Utc};
use sqlbuild_recall::records::models::RecallValue;
use sqlbuild_recall::store::main::ensure_sqlite_schema::ensure_sqlite_schema;
use sqlbuild_recall::store::main::open_sqlite_store::open_sqlite_store;
use sqlbuild_recall::store::models::OpenMode;
use sqlbuild_recall::writer::main::delivered_invocations::delivered_invocations;
use uuid::Uuid;

use crate::platform::main::work::connect_location_work::connect_location_work;
use crate::runs::models::{RunChange, RunChangeRequest, SqlRunHost};
use crate::scheduler::tests::contracts::helpers::{acquire_lease, hold_lease};
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use crate::worker::main::connect_worker::connect_worker;
use crate::worker::main::start_worker::start_worker;
use dagnet_auth::credentials::main::tokens::issue_token::issue_token;
use dagnet_auth::credentials::models::{AuditContext, CredentialScope};
use dagnet_server::run_process::models::RunProcessSignal;
use dagnet_server::runs::constants::NODE_WAITS_CLEARED_EVENT;
use dagnet_server::runs::constants::NODE_WAITS_EVENT;
use dagnet_server::runs::main::execution::change_run::change_run;
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use dagnet_server::runs::main::recall_delivery::listed_ranges::listed_ranges;
use dagnet_server::runs::main::recall_delivery::recall_deliveries_in::recall_deliveries_in;
use dagnet_server::runs::models::NodeOutcome;
use dagnet_server::runs::models::RecallDeliveryInvocation;
use dagnet_server::runs::models::RecallDeliveryRunCursor;
use dagnet_server::runs::models::RecallDeliveryWindow;
use dagnet_server::runs::models::RunAuthority;
use dagnet_server::runs::models::RunOutcome;
use dagnet_server::runs::models::RunReasonCode;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{Parameter, TransactionMode};

use crate::api::tests::helpers::{start_api, stop_api};
use crate::api::tests::recall_delivery_helpers::{
    STARTED_AT, cells, copy, count, envelope, finish, lifecycle_batch, lifecycle_payload_fields,
    listed_runs, paged_runs, seed_ended_runs, seed_worker_events, server_count,
    server_invocations_rows, store_run_status, stored_worker_invocations, unread_on_day,
    window_listing, worker_signalled,
};
use crate::api::tests::recall_helpers::recall_contract;
use crate::api::tests::test_types::{
    RecallDeliveryTestCase, RecallListingPagesTestCase, RecallListingWindowsTestCase,
    RecallListingWorkTestCase, RecallSliceCoverageTestCase, RecallWindowBoundsTestCase,
    ReportedEndingTestCase, SchedulerDecisionDeliveryTestCase,
};
use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::store_helpers::{
    close_test_store, costliest_writer_turn, open_test_store, run,
};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::tests::claim_helpers::{
    finish as claim_finish, keys, node_finished, report, succeed,
};
use crate::runs::tests::helpers::{queue, request, snapshot};

/// Runs the listing-work test seeds; read row by row, 2,000 rows in each of their invocations take hundreds of times the steps of 10.
const LISTED_RUNS: usize = 20;
/// The listing's SQLite steps for `LISTED_RUNS` runs of 10 rows in each invocation, with room for planner changes.
const FEW_ROWS_LISTING_STEPS: u64 = 40_000;
/// The listing's SQLite steps for `LISTED_RUNS` runs of 2,000 rows in each invocation: worker invocations cost a few index entries each, a scheduler decision is read from its invocation's events, and reading every row of every invocation takes more than twice this.
const MANY_ROWS_LISTING_STEPS: u64 = 1_000_000;
/// Runs the windows test places, as when each ended in minutes before the listing; the store keeps 90 days, and the server 60.
const WINDOW_RUNS: [(&str, i64); 9] = [
    ("before the store's retention", -91 * 24 * 60),
    ("between the retention and the prune edge", -89 * 24 * 60),
    ("awaiting its prune", -(60 * 24 * 60 + 30)),
    ("inside the prune edge", -(59 * 24 + 1) * 60),
    ("past the prune edge", -(59 * 24 - 1) * 60),
    ("inside the time-of-day slice", -(45 * 24 - 1) * 60),
    ("past the time-of-day slice", -(45 * 24 - 8) * 60),
    ("between the slice and the recent runs", -3 * 60),
    ("recent", -60),
];

#[test]
fn given_a_finished_server_run_when_its_location_copies_its_recall_then_the_target_store_holds_it_once()
 {
    let test_cases = [
        RecallDeliveryTestCase {
            description: "SQLite control store",
            backend: Backend::Sqlite,
            expected_payload_fields: (4, "E001"),
            expected_promoted: (12.75, 9),
        },
        RecallDeliveryTestCase {
            description: "PostgreSQL control store",
            backend: Backend::Postgres,
            expected_payload_fields: (4, "E001"),
            expected_promoted: (12.75, 9),
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let location = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            let other = create_location(store, "inventory", "test-admin")
                .await
                .expect("other location");
            let baseline = snapshot(location);
            let publication = publish_snapshot(store, &baseline).await.expect("publish");
            queue(
                store,
                &request((location, publication.snapshot_id), 1, 0, &["orders"]),
            )
            .await;
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("acquire")
                .expect("leader");
            let holder = hold_lease(store, &lease);
            let claim = claim_next_run::<SqlRunHost>(store, &lease, &BTreeMap::new(), None)
                .await
                .expect("claim")
                .expect("work");
            let identity = (claim.request.run_id, claim.claim_id);
            let issue = |scope| async move {
                issue_token(
                    store,
                    &AuditContext {
                        actor: "test-admin".into(),
                        granting_role: "admin".into(),
                        request_id: Uuid::now_v7(),
                        ip_address: None,
                    },
                    scope,
                    Utc::now() + chrono::Duration::hours(1),
                )
                .await
                .expect("token")
                .bearer
            };
            let worker_bearer = issue(CredentialScope::Run {
                run_id: identity.0,
                claim_id: identity.1,
            })
            .await;
            let location_bearer = issue(CredentialScope::Location {
                location_id: location,
            })
            .await;
            let other_bearer = issue(CredentialScope::Location { location_id: other }).await;
            let api = start_api(store).await;
            let worker = connect_worker(&api.url, &worker_bearer, identity).expect("worker client");
            let client = connect_location_work((&api.url, &location_bearer), location)
                .expect("location client");
            let foreign = connect_location_work((&api.url, &other_bearer), other)
                .expect("other location client");
            change_run::<SqlRunHost>(
                store,
                RunAuthority::Scheduler(&lease),
                &RunChangeRequest {
                    event_id: Uuid::now_v7(),
                    run_id: identity.0,
                    claim_id: Some(identity.1),
                    change: RunChange::Launched { container_id: None },
                },
            )
            .await
            .expect("record process launch");
            start_worker(&worker, &baseline)
                .await
                .expect("verified start");
            recall_contract(store, &worker, identity.1).await;
            worker
                .publish_recall(&lifecycle_batch())
                .await
                .expect("publish a lifecycle event");
            let since = Utc::now() - chrono::Duration::days(1);
            let execution = format!("worker/{}/execution", identity.1);
            assert!(
                listed_runs(&client, since)
                    .await
                    .expect("list while running")
                    .is_empty(),
                "{}: a running run's Recall waits until it finishes",
                test_case.description
            );
            assert!(
                client
                    .recall_delivery_page("development", (&execution, None))
                    .await
                    .expect("page while running")
                    .is_none(),
                "{}",
                test_case.description
            );
            finish(&worker).await;

            let listed = listed_runs(&client, since)
                .await
                .expect("list finished run");
            let ids: Vec<String> = listed
                .iter()
                .map(|invocation| invocation.invocation_id.clone())
                .collect();
            assert_eq!(
                ids.iter().cloned().collect::<BTreeSet<String>>(),
                stored_worker_invocations(store, identity.1).await,
                "{}: every worker invocation the server holds is listed once",
                test_case.description
            );
            assert!(ids.contains(&execution), "{}", test_case.description);
            assert!(
                listed
                    .iter()
                    .all(|invocation| invocation.run_id == identity.0),
                "{}",
                test_case.description
            );
            assert!(
                listed_runs(&client, Utc::now() + chrono::Duration::hours(1))
                    .await
                    .expect("list after the window")
                    .is_empty(),
                "{}: runs that ended before the window are left out",
                test_case.description
            );
            for (reader, target) in [(&foreign, "development"), (&client, "validation")] {
                assert!(
                    reader
                        .recall_delivery_page(target, (&execution, None))
                        .await
                        .expect("scoped page")
                        .is_none(),
                    "{}: another location or target cannot read the invocation",
                    test_case.description
                );
            }

            let lifecycle = format!("worker/{}/lifecycle", identity.1);
            let page = client
                .recall_delivery_page("development", (&lifecycle, None))
                .await
                .expect("lifecycle page")
                .expect("held invocation");
            assert_eq!(
                lifecycle_payload_fields(&page),
                vec![(
                    serde_json::json!(test_case.expected_payload_fields.0),
                    serde_json::json!(test_case.expected_payload_fields.1)
                )],
                "{}: a lifecycle event's payload travels whole, with the fields the server keeps only in columns",
                test_case.description
            );
            let directory = tempfile::tempdir().expect("target directory");
            let target =
                open_sqlite_store(&directory.path().join("recall.db"), OpenMode::ReadWrite)
                    .expect("target store");
            ensure_sqlite_schema(&target, &envelope("setup", ""), STARTED_AT)
                .expect("target schema");
            let mut pages: usize = 0;
            for invocation in &listed {
                pages += copy(&client, &target, invocation, "one").await;
            }
            assert!(
                pages > listed.len(),
                "{}: a large invocation spans several pages",
                test_case.description
            );
            assert_eq!(
                delivered_invocations(&target, &ids).expect("delivered"),
                server_invocations_rows(store, &ids).await,
                "{}: the target holds the invocations row of each invocation that has one",
                test_case.description
            );
            assert_eq!(
                cells(
                    &target,
                    &format!(
                        "SELECT duration_ms, row_count FROM events WHERE invocation_id='{execution}'"
                    )
                ),
                vec![vec![
                    RecallValue::Real(test_case.expected_promoted.0),
                    RecallValue::Integer(test_case.expected_promoted.1)
                ]],
                "{}: promoted event fields read as the worker wrote them",
                test_case.description
            );
            for table in ["output", "events", "artifacts"] {
                assert_eq!(
                    count(&target, table, &ids),
                    server_count(store, table, &ids).await,
                    "{}: every {table} row arrives",
                    test_case.description
                );
            }
            for invocation in &listed {
                copy(&client, &target, invocation, "two").await;
            }
            assert_eq!(
                count(&target, "events", &ids),
                server_count(store, "events", &ids).await,
                "{}: a second copy adds nothing",
                test_case.description
            );
            stop_api(api).await;
            holder.abort();
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_finished_run_that_waited_for_a_held_node_when_its_location_copies_its_recall_then_the_target_store_holds_the_scheduler_decisions()
 {
    let holder = RecallValue::Text(Uuid::from_u128(1).to_string());
    let test_cases = [
        SchedulerDecisionDeliveryTestCase {
            description: "SQLite control store, holder in the same location",
            backend: Backend::Sqlite,
            holder_location: 0,
            expected_holder: holder.clone(),
        },
        SchedulerDecisionDeliveryTestCase {
            description: "SQLite control store, holder in another location",
            backend: Backend::Sqlite,
            holder_location: 1,
            expected_holder: RecallValue::Null,
        },
        SchedulerDecisionDeliveryTestCase {
            description: "PostgreSQL control store, holder in the same location",
            backend: Backend::Postgres,
            holder_location: 0,
            expected_holder: holder,
        },
        SchedulerDecisionDeliveryTestCase {
            description: "PostgreSQL control store, holder in another location",
            backend: Backend::Postgres,
            holder_location: 1,
            expected_holder: RecallValue::Null,
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let mut scopes: Vec<(Uuid, Uuid)> = Vec::new();
            for name in ["orders", "inventory"] {
                let location = create_location(store, name, "test-admin")
                    .await
                    .expect("location");
                let published = publish_snapshot(store, &snapshot(location))
                    .await
                    .expect("snapshot");
                scopes.push((location, published.snapshot_id));
            }
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let holder = hold_lease(store, &lease);
            let limits = BTreeMap::new();
            queue(
                store,
                &request(scopes[test_case.holder_location], 1, 0, &["orders"]),
            )
            .await;
            let holding = claim_next_run::<SqlRunHost>(store, &lease, &limits, None)
                .await
                .expect("claim")
                .expect("the holder starts");
            report(store, &holding, RunChange::Started).await;
            queue(store, &request(scopes[0], 2, 0, &["orders", "customers"])).await;
            let waiting = claim_next_run::<SqlRunHost>(store, &lease, &limits, None)
                .await
                .expect("claim")
                .expect("the waiting run starts");
            report(
                store,
                &holding,
                RunChange::ClaimsReleased {
                    node_keys: keys(&["orders"]),
                },
            )
            .await;
            succeed(store, &waiting).await;
            report(
                store,
                &holding,
                node_finished("orders", NodeOutcome::Success),
            )
            .await;
            report(
                store,
                &holding,
                RunChange::Finished {
                    outcome: RunOutcome::Success,
                    reason: "built".into(),
                    reason_code: None,
                    exit_code: Some(0),
                    help: None,
                },
            )
            .await;
            let bearer = issue_token(
                store,
                &AuditContext {
                    actor: "test-admin".into(),
                    granting_role: "admin".into(),
                    request_id: Uuid::now_v7(),
                    ip_address: None,
                },
                CredentialScope::Location {
                    location_id: scopes[0].0,
                },
                Utc::now() + chrono::Duration::hours(1),
            )
            .await
            .expect("token")
            .bearer;
            let api = start_api(store).await;
            let client =
                connect_location_work((&api.url, &bearer), scopes[0].0).expect("location client");
            let scheduler = format!("scheduler/{}", waiting.request.run_id);
            let listed: Vec<RecallDeliveryInvocation> =
                listed_runs(&client, Utc::now() - chrono::Duration::days(1))
                    .await
                    .expect("list finished runs")
                    .into_iter()
                    .filter(|invocation| invocation.invocation_id == scheduler)
                    .collect();
            assert_eq!(
                listed.len(),
                1,
                "{}: the waiting run's scheduler decisions are listed once",
                test_case.description
            );
            for unread in [
                format!("scheduler/{}", waiting.request.run_id.simple()),
                format!("scheduler/{}", holding.request.run_id),
            ] {
                assert!(
                    client
                        .recall_delivery_page("development", (&unread, None))
                        .await
                        .expect("page")
                        .is_none(),
                    "{}: {unread} has no decisions to copy under that ID",
                    test_case.description
                );
            }
            let directory = tempfile::tempdir().expect("target directory");
            let target =
                open_sqlite_store(&directory.path().join("recall.db"), OpenMode::ReadWrite)
                    .expect("target store");
            ensure_sqlite_schema(&target, &envelope("setup", ""), STARTED_AT)
                .expect("target schema");
            copy(&client, &target, &listed[0], "one").await;
            assert_eq!(
                cells(
                    &target,
                    &format!(
                        "SELECT event_type, json_extract(payload, '$.waits[0].run_id') FROM recall_events \
                         WHERE invocation_id='{scheduler}' ORDER BY invocation_sequence"
                    )
                ),
                [NODE_WAITS_EVENT, NODE_WAITS_CLEARED_EVENT]
                    .map(|kind| vec![
                        RecallValue::Text(kind.into()),
                        test_case.expected_holder.clone()
                    ])
                    .to_vec(),
                "{}: the target holds the wait and its release, naming the holder only within the location",
                test_case.description
            );
            assert_eq!(
                delivered_invocations(&target, std::slice::from_ref(&scheduler))
                    .expect("delivered"),
                BTreeSet::from([scheduler.clone()]),
                "{}: the copy counts as delivered, so the next pass skips it",
                test_case.description
            );
            stop_api(api).await;
            holder.abort();
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_ended_runs_whose_invocations_hold_many_rows_when_their_location_lists_them_then_the_listing_takes_far_fewer_steps_than_a_read_of_every_row()
 {
    let test_cases = [
        RecallListingWorkTestCase {
            description: "10 rows in each invocation",
            rows_per_invocation: 10,
            expected_listed: LISTED_RUNS * 4,
            expected_steps_at_most: FEW_ROWS_LISTING_STEPS,
        },
        RecallListingWorkTestCase {
            description: "2,000 rows in each invocation",
            rows_per_invocation: 2_000,
            expected_listed: LISTED_RUNS * 4,
            expected_steps_at_most: MANY_ROWS_LISTING_STEPS,
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(Backend::Sqlite).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let location = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            let publication = publish_snapshot(store, &snapshot(location))
                .await
                .expect("publish");
            let ended = seed_ended_runs(
                store,
                (location, publication.snapshot_id),
                (LISTED_RUNS, test_case.rows_per_invocation),
            )
            .await;
            let (listed, (_, steps)) = costliest_writer_turn(async {
                let transaction = begin(store, TransactionMode::Write).await.expect("begin");
                let (transaction, page) = recall_deliveries_in::<SqlRunHost>(
                    transaction,
                    (location, "development"),
                    &RecallDeliveryWindow {
                        since: ended - TimeDelta::minutes(1),
                        after: None,
                        limit: None,
                        run_log_days: None,
                    },
                )
                .await
                .expect("list");
                let listed = page.invocations;
                commit(transaction).await.expect("commit");
                listed
            })
            .await;
            eprintln!(
                "{}: {} listed in {steps} steps",
                test_case.description,
                listed.len()
            );
            assert_eq!(
                (listed.len(), steps <= test_case.expected_steps_at_most),
                (test_case.expected_listed, true),
                "{}: every worker invocation and scheduler decision is listed, reading a few index entries per worker invocation rather than its rows; {steps} steps",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_more_ended_runs_than_a_page_when_their_location_lists_them_page_by_page_then_it_reads_every_invocation_once_in_the_unpaged_order()
 {
    let test_cases = [
        RecallListingPagesTestCase {
            description: "SQLite, fewer runs than a page",
            backend: Backend::Sqlite,
            runs: 3,
            expected_pages: 1,
        },
        RecallListingPagesTestCase {
            description: "SQLite, exactly a page of runs, all ending at the same time",
            backend: Backend::Sqlite,
            runs: 200,
            expected_pages: 1,
        },
        RecallListingPagesTestCase {
            description: "SQLite, two and a half pages of runs, all ending at the same time",
            backend: Backend::Sqlite,
            runs: 450,
            expected_pages: 3,
        },
        RecallListingPagesTestCase {
            description: "PostgreSQL, two and a half pages of runs, all ending at the same time",
            backend: Backend::Postgres,
            runs: 450,
            expected_pages: 3,
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let location = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            let publication = publish_snapshot(store, &snapshot(location))
                .await
                .expect("publish");
            let ended = seed_ended_runs(
                store,
                (location, publication.snapshot_id),
                (test_case.runs, 1),
            )
            .await;
            let since = ended - TimeDelta::minutes(1);
            let transaction = begin(store, TransactionMode::Read).await.expect("begin");
            let (transaction, whole) = recall_deliveries_in::<SqlRunHost>(
                transaction,
                (location, "development"),
                &RecallDeliveryWindow {
                    since,
                    after: None,
                    limit: None,
                    run_log_days: None,
                },
            )
            .await
            .expect("unpaged listing");
            commit(transaction).await.expect("commit");
            let bearer = issue_token(
                store,
                &AuditContext {
                    actor: "test-admin".into(),
                    granting_role: "admin".into(),
                    request_id: Uuid::now_v7(),
                    ip_address: None,
                },
                CredentialScope::Location {
                    location_id: location,
                },
                Utc::now() + chrono::Duration::hours(1),
            )
            .await
            .expect("token")
            .bearer;
            let api = start_api(store).await;
            let client =
                connect_location_work((&api.url, &bearer), location).expect("location client");
            let (paged, pages) = paged_runs(&client, since).await.expect("paged listing");
            stop_api(api).await;
            close_test_store(fixture).await;
            assert_eq!(
                (paged.len(), pages, paged == whole.invocations),
                (test_case.runs * 4, test_case.expected_pages, true),
                "{}: the pages hold the unpaged listing's invocations once each, in its order",
                test_case.description
            );
        });
    }
}

#[test]
fn given_runs_across_the_stores_retention_when_a_location_lists_them_with_the_servers_log_retention_then_only_recent_sliced_and_nearly_pruned_runs_are_read_whole_or_paged()
 {
    let test_cases = [
        RecallListingWindowsTestCase {
            description: "SQLite, rolling windows",
            backend: Backend::Sqlite,
            run_log_days: Some(60),
            expected_listed: &[
                "awaiting its prune",
                "inside the prune edge",
                "inside the time-of-day slice",
                "recent",
            ],
        },
        RecallListingWindowsTestCase {
            description: "PostgreSQL, rolling windows",
            backend: Backend::Postgres,
            run_log_days: Some(60),
            expected_listed: &[
                "awaiting its prune",
                "inside the prune edge",
                "inside the time-of-day slice",
                "recent",
            ],
        },
        RecallListingWindowsTestCase {
            description: "SQLite, every run since the store's retention",
            backend: Backend::Sqlite,
            run_log_days: None,
            expected_listed: &[
                "between the retention and the prune edge",
                "awaiting its prune",
                "inside the prune edge",
                "past the prune edge",
                "inside the time-of-day slice",
                "past the time-of-day slice",
                "between the slice and the recent runs",
                "recent",
            ],
        },
    ];
    let listed_at: chrono::DateTime<Utc> = "2026-06-15T12:00:00Z".parse().expect("noon");
    let since = listed_at - TimeDelta::days(90);
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let location = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            let publication = publish_snapshot(store, &snapshot(location))
                .await
                .expect("publish");
            seed_ended_runs(
                store,
                (location, publication.snapshot_id),
                (WINDOW_RUNS.len(), 1),
            )
            .await;
            let transaction = begin(store, TransactionMode::Write).await.expect("begin");
            let (mut transaction, seeded) = query(
                transaction,
                "SELECT run_id FROM sqb_runs ORDER BY run_id",
                vec![],
            )
            .await
            .expect("seeded runs");
            let mut labels: BTreeMap<Uuid, &str> = BTreeMap::new();
            for (row, (label, minutes)) in seeded.iter().zip(WINDOW_RUNS) {
                let run_id = Uuid::parse_str(row["run_id"].as_str().expect("run")).expect("uuid");
                (transaction, _) = query(
                    transaction,
                    "UPDATE sqb_runs SET ended_at=$1 WHERE run_id=$2",
                    vec![
                        Parameter::Time(listed_at + TimeDelta::minutes(minutes)),
                        Parameter::Id(run_id),
                    ],
                )
                .await
                .expect("placed run");
                labels.insert(run_id, label);
            }
            commit(transaction).await.expect("commit");
            let first = RecallDeliveryRunCursor {
                ended_at: since - TimeDelta::seconds(1),
                run_id: Uuid::nil(),
                listed_at,
            };
            let mut listings: Vec<Vec<&str>> = Vec::new();
            for limit in [None, Some(2)] {
                let window = RecallDeliveryWindow {
                    since,
                    after: Some(first),
                    limit,
                    run_log_days: test_case.run_log_days,
                };
                let mut listed: Vec<&str> = window_listing(store, location, window)
                    .await
                    .iter()
                    .map(|invocation| labels[&invocation.run_id])
                    .collect();
                listed.dedup();
                listings.push(listed);
            }
            assert_eq!(
                listings,
                vec![test_case.expected_listed.to_vec(); 2],
                "{}: whole, then two runs a page",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_day_of_listings_every_five_or_ten_minutes_when_their_slices_are_joined_then_every_run_in_the_stores_retention_is_read()
 {
    let test_cases = [
        RecallSliceCoverageTestCase {
            description: "a 7-day store, listed 100 s into each slice",
            retention_days: 7,
            pass_offset_seconds: 100,
            pass_interval_seconds: 300,
            run_step_seconds: 97,
            expected_unread: &[],
        },
        RecallSliceCoverageTestCase {
            description: "a 7-day store, listed every other slice",
            retention_days: 7,
            pass_offset_seconds: 100,
            pass_interval_seconds: 600,
            run_step_seconds: 97,
            expected_unread: &[],
        },
        RecallSliceCoverageTestCase {
            description: "a 1-day store, listed 250 s into each slice",
            retention_days: 1,
            pass_offset_seconds: 250,
            pass_interval_seconds: 300,
            run_step_seconds: 13,
            expected_unread: &[],
        },
        RecallSliceCoverageTestCase {
            description: "a 90-day store, listed as each slice starts",
            retention_days: 90,
            pass_offset_seconds: 0,
            pass_interval_seconds: 300,
            run_step_seconds: 997,
            expected_unread: &[],
        },
    ];
    let day: chrono::DateTime<Utc> = "2026-06-15T00:00:00Z".parse().expect("midnight");
    for test_case in test_cases {
        let retention = TimeDelta::days(test_case.retention_days);
        let oldest = day - retention + TimeDelta::hours(1);
        let ends: Vec<chrono::DateTime<Utc>> = (0..(day - TimeDelta::hours(3) - oldest)
            .num_seconds())
            .step_by(test_case.run_step_seconds)
            .map(|offset| oldest + TimeDelta::seconds(offset))
            .collect();
        let unread: Vec<String> = unread_on_day(
            (
                day,
                TimeDelta::seconds(test_case.pass_offset_seconds),
                TimeDelta::seconds(test_case.pass_interval_seconds),
            ),
            retention,
            &ends,
        )
        .iter()
        .map(chrono::DateTime::to_rfc3339)
        .collect();
        assert_eq!(
            unread, test_case.expected_unread,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_listing_that_names_a_time_at_the_calendars_edge_when_its_windows_are_placed_then_it_lists_every_run_since_instead_of_failing()
 {
    let noon: chrono::DateTime<Utc> = "2026-06-15T12:00:00Z".parse().expect("noon");
    let earliest = chrono::DateTime::<Utc>::MIN_UTC;
    let test_cases = [
        RecallWindowBoundsTestCase {
            description: "a location's retention that starts at the calendar's first instant",
            listed_at: noon,
            since: earliest,
            expected_ranges: vec![(earliest, None)],
        },
        RecallWindowBoundsTestCase {
            description: "a continued listing that names the calendar's first hour as its listing time",
            listed_at: earliest + TimeDelta::hours(1),
            since: earliest,
            expected_ranges: vec![(earliest, None)],
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            listed_ranges(test_case.listed_at, test_case.since, Some(14)),
            test_case.expected_ranges,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_finished_run_whose_worker_ending_never_reached_the_server_when_its_location_copies_it_then_the_target_reads_the_run_outcome_unless_the_worker_was_killed()
 {
    let test_cases = [
        ReportedEndingTestCase {
            description: "SQLite control store, a run that succeeded",
            backend: Backend::Sqlite,
            worker_events: &[("invocation_started", 1), ("statement_completed", 1)],
            late_events: &[],
            worker_reports: || Vec::new(),
            scheduler_changes: |_| Vec::new(),
            worker_finishes: &[(NodeOutcome::Success, RunOutcome::Success)],
            stored_statuses: &[],
            expected_endings: vec![("invocation_completed", "scheduler")],
            expected_status: "completed",
            expected_duration: "from start",
        },
        ReportedEndingTestCase {
            description: "SQLite control store, a run that failed",
            backend: Backend::Sqlite,
            worker_events: &[("invocation_started", 1), ("statement_completed", 1)],
            late_events: &[],
            worker_reports: || Vec::new(),
            scheduler_changes: |_| Vec::new(),
            worker_finishes: &[(NodeOutcome::Failed, RunOutcome::Failed)],
            stored_statuses: &[],
            expected_endings: vec![("invocation_failed", "scheduler")],
            expected_status: "failed",
            expected_duration: "from start",
        },
        ReportedEndingTestCase {
            description: "SQLite control store, a run whose worker's own ending arrived",
            backend: Backend::Sqlite,
            worker_events: &[
                ("invocation_started", 1),
                ("statement_completed", 1),
                ("invocation_completed", 1),
            ],
            late_events: &[],
            worker_reports: || Vec::new(),
            scheduler_changes: |_| Vec::new(),
            worker_finishes: &[(NodeOutcome::Failed, RunOutcome::Failed)],
            stored_statuses: &[],
            expected_endings: vec![("invocation_completed", "sqlbuild")],
            expected_status: "completed",
            expected_duration: "none",
        },
        ReportedEndingTestCase {
            description: "SQLite control store, a run whose worker was killed",
            backend: Backend::Sqlite,
            worker_events: &[("invocation_started", 1), ("statement_completed", 1)],
            late_events: &[],
            worker_reports: || Vec::new(),
            scheduler_changes: |_| vec![worker_signalled(RunProcessSignal::Kill)],
            worker_finishes: &[(NodeOutcome::Failed, RunOutcome::Failed)],
            stored_statuses: &[],
            expected_endings: Vec::new(),
            expected_status: "unknown",
            expected_duration: "none",
        },
        ReportedEndingTestCase {
            description: "SQLite control store, a run whose worker was only asked to stop",
            backend: Backend::Sqlite,
            worker_events: &[("invocation_started", 1), ("statement_completed", 1)],
            late_events: &[],
            worker_reports: || Vec::new(),
            scheduler_changes: |_| vec![worker_signalled(RunProcessSignal::Terminate)],
            worker_finishes: &[(NodeOutcome::Failed, RunOutcome::Failed)],
            stored_statuses: &[],
            expected_endings: vec![("invocation_failed", "scheduler")],
            expected_status: "failed",
            expected_duration: "from start",
        },
        ReportedEndingTestCase {
            description: "SQLite control store, a run whose worker was lost while it ran",
            backend: Backend::Sqlite,
            worker_events: &[("invocation_started", 1), ("statement_completed", 1)],
            late_events: &[],
            worker_reports: || vec![RunChange::Started],
            scheduler_changes: |claim| {
                vec![
                    RunChange::WorkerLost {
                        worker_id: claim,
                        last_heartbeat_at: None,
                        exit_code: Some(137),
                    },
                    RunChange::Finished {
                        outcome: RunOutcome::Failed,
                        reason: "the worker stopped".into(),
                        reason_code: Some(RunReasonCode::RunProcessLost),
                        exit_code: Some(137),
                        help: None,
                    },
                ]
            },
            worker_finishes: &[],
            stored_statuses: &[],
            expected_endings: Vec::new(),
            expected_status: "unknown",
            expected_duration: "none",
        },
        ReportedEndingTestCase {
            description: "SQLite control store, a run whose worker was lost before it started",
            backend: Backend::Sqlite,
            worker_events: &[("invocation_started", 1), ("statement_completed", 1)],
            late_events: &[],
            worker_reports: || Vec::new(),
            scheduler_changes: |_| {
                vec![RunChange::Finished {
                    outcome: RunOutcome::Failed,
                    reason: "the worker stopped".into(),
                    reason_code: Some(RunReasonCode::RunProcessLost),
                    exit_code: Some(137),
                    help: None,
                }]
            },
            worker_finishes: &[],
            stored_statuses: &[],
            expected_endings: Vec::new(),
            expected_status: "unknown",
            expected_duration: "none",
        },
        ReportedEndingTestCase {
            description: "SQLite control store, a blocked group member",
            backend: Backend::Sqlite,
            worker_events: &[("invocation_started", 1), ("statement_completed", 1)],
            late_events: &[],
            worker_reports: || Vec::new(),
            scheduler_changes: |_| Vec::new(),
            worker_finishes: &[(NodeOutcome::Failed, RunOutcome::Failed)],
            stored_statuses: &["blocked"],
            expected_endings: vec![("invocation_failed", "scheduler")],
            expected_status: "failed",
            expected_duration: "from start",
        },
        ReportedEndingTestCase {
            description: "SQLite control store, a run whose events fill a page",
            backend: Backend::Sqlite,
            worker_events: &[("invocation_started", 1), ("statement_completed", 499)],
            late_events: &[],
            worker_reports: || Vec::new(),
            scheduler_changes: |_| Vec::new(),
            worker_finishes: &[(NodeOutcome::Success, RunOutcome::Success)],
            stored_statuses: &[],
            expected_endings: vec![("invocation_completed", "scheduler")],
            expected_status: "completed",
            expected_duration: "from start",
        },
        ReportedEndingTestCase {
            description: "SQLite control store, a run whose ending is the last row of a page",
            backend: Backend::Sqlite,
            worker_events: &[("invocation_started", 1), ("statement_completed", 498)],
            late_events: &[],
            worker_reports: || Vec::new(),
            scheduler_changes: |_| Vec::new(),
            worker_finishes: &[(NodeOutcome::Success, RunOutcome::Success)],
            stored_statuses: &[],
            expected_endings: vec![("invocation_completed", "scheduler")],
            expected_status: "completed",
            expected_duration: "from start",
        },
        ReportedEndingTestCase {
            description: "PostgreSQL control store, a run that succeeded",
            backend: Backend::Postgres,
            worker_events: &[("invocation_started", 1), ("statement_completed", 1)],
            late_events: &[],
            worker_reports: || Vec::new(),
            scheduler_changes: |_| Vec::new(),
            worker_finishes: &[(NodeOutcome::Success, RunOutcome::Success)],
            stored_statuses: &[],
            expected_endings: vec![("invocation_completed", "scheduler")],
            expected_status: "completed",
            expected_duration: "from start",
        },
        ReportedEndingTestCase {
            description: "PostgreSQL control store, a run that failed",
            backend: Backend::Postgres,
            worker_events: &[("invocation_started", 1), ("statement_completed", 1)],
            late_events: &[],
            worker_reports: || Vec::new(),
            scheduler_changes: |_| Vec::new(),
            worker_finishes: &[(NodeOutcome::Failed, RunOutcome::Failed)],
            stored_statuses: &[],
            expected_endings: vec![("invocation_failed", "scheduler")],
            expected_status: "failed",
            expected_duration: "from start",
        },
        ReportedEndingTestCase {
            description: "PostgreSQL control store, a run whose worker's own ending arrived",
            backend: Backend::Postgres,
            worker_events: &[
                ("invocation_started", 1),
                ("statement_completed", 1),
                ("invocation_completed", 1),
            ],
            late_events: &[],
            worker_reports: || Vec::new(),
            scheduler_changes: |_| Vec::new(),
            worker_finishes: &[(NodeOutcome::Failed, RunOutcome::Failed)],
            stored_statuses: &[],
            expected_endings: vec![("invocation_completed", "sqlbuild")],
            expected_status: "completed",
            expected_duration: "none",
        },
        ReportedEndingTestCase {
            description: "PostgreSQL control store, a run whose worker was killed",
            backend: Backend::Postgres,
            worker_events: &[("invocation_started", 1), ("statement_completed", 1)],
            late_events: &[],
            worker_reports: || Vec::new(),
            scheduler_changes: |_| vec![worker_signalled(RunProcessSignal::Kill)],
            worker_finishes: &[(NodeOutcome::Failed, RunOutcome::Failed)],
            stored_statuses: &[],
            expected_endings: Vec::new(),
            expected_status: "unknown",
            expected_duration: "none",
        },
        ReportedEndingTestCase {
            description: "PostgreSQL control store, a run whose worker was only asked to stop",
            backend: Backend::Postgres,
            worker_events: &[("invocation_started", 1), ("statement_completed", 1)],
            late_events: &[],
            worker_reports: || Vec::new(),
            scheduler_changes: |_| vec![worker_signalled(RunProcessSignal::Terminate)],
            worker_finishes: &[(NodeOutcome::Failed, RunOutcome::Failed)],
            stored_statuses: &[],
            expected_endings: vec![("invocation_failed", "scheduler")],
            expected_status: "failed",
            expected_duration: "from start",
        },
        ReportedEndingTestCase {
            description: "PostgreSQL control store, a run whose worker was lost while it ran",
            backend: Backend::Postgres,
            worker_events: &[("invocation_started", 1), ("statement_completed", 1)],
            late_events: &[],
            worker_reports: || vec![RunChange::Started],
            scheduler_changes: |claim| {
                vec![
                    RunChange::WorkerLost {
                        worker_id: claim,
                        last_heartbeat_at: None,
                        exit_code: Some(137),
                    },
                    RunChange::Finished {
                        outcome: RunOutcome::Failed,
                        reason: "the worker stopped".into(),
                        reason_code: Some(RunReasonCode::RunProcessLost),
                        exit_code: Some(137),
                        help: None,
                    },
                ]
            },
            worker_finishes: &[],
            stored_statuses: &[],
            expected_endings: Vec::new(),
            expected_status: "unknown",
            expected_duration: "none",
        },
        ReportedEndingTestCase {
            description: "PostgreSQL control store, a run whose worker was lost before it started",
            backend: Backend::Postgres,
            worker_events: &[("invocation_started", 1), ("statement_completed", 1)],
            late_events: &[],
            worker_reports: || Vec::new(),
            scheduler_changes: |_| {
                vec![RunChange::Finished {
                    outcome: RunOutcome::Failed,
                    reason: "the worker stopped".into(),
                    reason_code: Some(RunReasonCode::RunProcessLost),
                    exit_code: Some(137),
                    help: None,
                }]
            },
            worker_finishes: &[],
            stored_statuses: &[],
            expected_endings: Vec::new(),
            expected_status: "unknown",
            expected_duration: "none",
        },
        ReportedEndingTestCase {
            description: "PostgreSQL control store, a blocked group member",
            backend: Backend::Postgres,
            worker_events: &[("invocation_started", 1), ("statement_completed", 1)],
            late_events: &[],
            worker_reports: || Vec::new(),
            scheduler_changes: |_| Vec::new(),
            worker_finishes: &[(NodeOutcome::Failed, RunOutcome::Failed)],
            stored_statuses: &["blocked"],
            expected_endings: vec![("invocation_failed", "scheduler")],
            expected_status: "failed",
            expected_duration: "from start",
        },
        ReportedEndingTestCase {
            description: "PostgreSQL control store, a run whose events fill a page",
            backend: Backend::Postgres,
            worker_events: &[("invocation_started", 1), ("statement_completed", 499)],
            late_events: &[],
            worker_reports: || Vec::new(),
            scheduler_changes: |_| Vec::new(),
            worker_finishes: &[(NodeOutcome::Success, RunOutcome::Success)],
            stored_statuses: &[],
            expected_endings: vec![("invocation_completed", "scheduler")],
            expected_status: "completed",
            expected_duration: "from start",
        },
        ReportedEndingTestCase {
            description: "PostgreSQL control store, a run whose ending is the last row of a page",
            backend: Backend::Postgres,
            worker_events: &[("invocation_started", 1), ("statement_completed", 498)],
            late_events: &[],
            worker_reports: || Vec::new(),
            scheduler_changes: |_| Vec::new(),
            worker_finishes: &[(NodeOutcome::Success, RunOutcome::Success)],
            stored_statuses: &[],
            expected_endings: vec![("invocation_completed", "scheduler")],
            expected_status: "completed",
            expected_duration: "from start",
        },
        ReportedEndingTestCase {
            description: "SQLite control store, a cancelled run whose worker's ending alone arrives late",
            backend: Backend::Sqlite,
            worker_events: &[("invocation_started", 1), ("statement_completed", 1)],
            late_events: &[("invocation_failed", 1, r#"{"signal_number": 15}"#)],
            worker_reports: || Vec::new(),
            scheduler_changes: |_| Vec::new(),
            worker_finishes: &[(NodeOutcome::Failed, RunOutcome::Cancelled)],
            stored_statuses: &[],
            expected_endings: vec![
                ("invocation_failed", "scheduler"),
                ("invocation_failed", "sqlbuild"),
            ],
            expected_status: "failed",
            expected_duration: "from start",
        },
        ReportedEndingTestCase {
            description: "SQLite control store, a cancelled run whose worker's last events arrive late",
            backend: Backend::Sqlite,
            worker_events: &[("invocation_started", 1)],
            late_events: &[
                ("statement_completed", 1, "{}"),
                ("invocation_failed", 1, r#"{"signal_number": 15}"#),
            ],
            worker_reports: || Vec::new(),
            scheduler_changes: |_| Vec::new(),
            worker_finishes: &[(NodeOutcome::Failed, RunOutcome::Cancelled)],
            stored_statuses: &[],
            expected_endings: vec![
                ("invocation_failed", "scheduler"),
                ("invocation_failed", "sqlbuild"),
            ],
            expected_status: "failed",
            expected_duration: "from start",
        },
        ReportedEndingTestCase {
            description: "SQLite control store, a run that failed as its worker closed Recall, whose completed ending alone arrives late",
            backend: Backend::Sqlite,
            worker_events: &[("invocation_started", 1), ("statement_completed", 1)],
            late_events: &[("invocation_completed", 1, "{}")],
            worker_reports: || Vec::new(),
            scheduler_changes: |_| Vec::new(),
            worker_finishes: &[(NodeOutcome::Success, RunOutcome::Failed)],
            stored_statuses: &[],
            expected_endings: vec![
                ("invocation_failed", "scheduler"),
                ("invocation_completed", "sqlbuild"),
            ],
            expected_status: "failed",
            expected_duration: "from start",
        },
        ReportedEndingTestCase {
            description: "SQLite control store, a run that failed as its worker closed Recall, whose last events arrive late",
            backend: Backend::Sqlite,
            worker_events: &[("invocation_started", 1)],
            late_events: &[
                ("statement_completed", 1, "{}"),
                ("invocation_completed", 1, "{}"),
            ],
            worker_reports: || Vec::new(),
            scheduler_changes: |_| Vec::new(),
            worker_finishes: &[(NodeOutcome::Success, RunOutcome::Failed)],
            stored_statuses: &[],
            expected_endings: vec![
                ("invocation_failed", "scheduler"),
                ("invocation_completed", "sqlbuild"),
            ],
            expected_status: "failed",
            expected_duration: "from start",
        },
        ReportedEndingTestCase {
            description: "PostgreSQL control store, a cancelled run whose worker's ending alone arrives late",
            backend: Backend::Postgres,
            worker_events: &[("invocation_started", 1), ("statement_completed", 1)],
            late_events: &[("invocation_failed", 1, r#"{"signal_number": 15}"#)],
            worker_reports: || Vec::new(),
            scheduler_changes: |_| Vec::new(),
            worker_finishes: &[(NodeOutcome::Failed, RunOutcome::Cancelled)],
            stored_statuses: &[],
            expected_endings: vec![
                ("invocation_failed", "scheduler"),
                ("invocation_failed", "sqlbuild"),
            ],
            expected_status: "failed",
            expected_duration: "from start",
        },
        ReportedEndingTestCase {
            description: "PostgreSQL control store, a cancelled run whose worker's last events arrive late",
            backend: Backend::Postgres,
            worker_events: &[("invocation_started", 1)],
            late_events: &[
                ("statement_completed", 1, "{}"),
                ("invocation_failed", 1, r#"{"signal_number": 15}"#),
            ],
            worker_reports: || Vec::new(),
            scheduler_changes: |_| Vec::new(),
            worker_finishes: &[(NodeOutcome::Failed, RunOutcome::Cancelled)],
            stored_statuses: &[],
            expected_endings: vec![
                ("invocation_failed", "scheduler"),
                ("invocation_failed", "sqlbuild"),
            ],
            expected_status: "failed",
            expected_duration: "from start",
        },
        ReportedEndingTestCase {
            description: "PostgreSQL control store, a run that failed as its worker closed Recall, whose completed ending alone arrives late",
            backend: Backend::Postgres,
            worker_events: &[("invocation_started", 1), ("statement_completed", 1)],
            late_events: &[("invocation_completed", 1, "{}")],
            worker_reports: || Vec::new(),
            scheduler_changes: |_| Vec::new(),
            worker_finishes: &[(NodeOutcome::Success, RunOutcome::Failed)],
            stored_statuses: &[],
            expected_endings: vec![
                ("invocation_failed", "scheduler"),
                ("invocation_completed", "sqlbuild"),
            ],
            expected_status: "failed",
            expected_duration: "from start",
        },
        ReportedEndingTestCase {
            description: "PostgreSQL control store, a run that failed as its worker closed Recall, whose last events arrive late",
            backend: Backend::Postgres,
            worker_events: &[("invocation_started", 1)],
            late_events: &[
                ("statement_completed", 1, "{}"),
                ("invocation_completed", 1, "{}"),
            ],
            worker_reports: || Vec::new(),
            scheduler_changes: |_| Vec::new(),
            worker_finishes: &[(NodeOutcome::Success, RunOutcome::Failed)],
            stored_statuses: &[],
            expected_endings: vec![
                ("invocation_failed", "scheduler"),
                ("invocation_completed", "sqlbuild"),
            ],
            expected_status: "failed",
            expected_duration: "from start",
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let location = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            let published = publish_snapshot(store, &snapshot(location))
                .await
                .expect("publish");
            queue(
                store,
                &request((location, published.snapshot_id), 1, 0, &["orders"]),
            )
            .await;
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("acquire")
                .expect("leader");
            let holder = hold_lease(store, &lease);
            let claim = claim_next_run::<SqlRunHost>(store, &lease, &BTreeMap::new(), None)
                .await
                .expect("claim")
                .expect("work");
            let execution = format!("worker/{}/execution", claim.claim_id);
            let started_at = Utc::now() - TimeDelta::seconds(5);
            let stored: Vec<(&str, usize, &str)> = test_case
                .worker_events
                .iter()
                .map(|(event, count)| (*event, *count, "{}"))
                .collect();
            seed_worker_events(
                store,
                (&execution, started_at - TimeDelta::hours(1), started_at),
                (0, &stored),
            )
            .await;
            for change in (test_case.worker_reports)() {
                report(store, &claim, change).await;
            }
            for change in (test_case.scheduler_changes)(claim.claim_id) {
                change_run::<SqlRunHost>(
                    store,
                    RunAuthority::Scheduler(&lease),
                    &RunChangeRequest {
                        event_id: Uuid::now_v7(),
                        run_id: claim.request.run_id,
                        claim_id: Some(claim.claim_id),
                        change,
                    },
                )
                .await
                .expect("record the scheduler's change");
            }
            for outcomes in test_case.worker_finishes {
                claim_finish(store, &claim, *outcomes).await;
            }
            for status in test_case.stored_statuses {
                store_run_status(store, claim.request.run_id, status).await;
            }
            let bearer = issue_token(
                store,
                &AuditContext {
                    actor: "test-admin".into(),
                    granting_role: "admin".into(),
                    request_id: Uuid::now_v7(),
                    ip_address: None,
                },
                CredentialScope::Location {
                    location_id: location,
                },
                Utc::now() + chrono::Duration::hours(1),
            )
            .await
            .expect("token")
            .bearer;
            let api = start_api(store).await;
            let client =
                connect_location_work((&api.url, &bearer), location).expect("location client");
            let listed: Vec<RecallDeliveryInvocation> =
                listed_runs(&client, Utc::now() - chrono::Duration::days(1))
                    .await
                    .expect("list finished runs")
                    .into_iter()
                    .filter(|invocation| invocation.invocation_id == execution)
                    .collect();
            assert_eq!(
                listed.len(),
                1,
                "{}: the invocation is listed",
                test_case.description
            );
            let directory = tempfile::tempdir().expect("target directory");
            let target =
                open_sqlite_store(&directory.path().join("recall.db"), OpenMode::ReadWrite)
                    .expect("target store");
            ensure_sqlite_schema(&target, &envelope("setup", ""), STARTED_AT)
                .expect("target schema");
            copy(&client, &target, &listed[0], "one").await;
            let worker_events: usize = stored.iter().map(|(_, count, _)| count).sum();
            seed_worker_events(
                store,
                (
                    &execution,
                    started_at - TimeDelta::hours(1),
                    Utc::now() + TimeDelta::minutes(1),
                ),
                (worker_events, test_case.late_events),
            )
            .await;
            copy(&client, &target, &listed[0], "two").await;
            assert_eq!(
                cells(
                    &target,
                    &format!(
                        "SELECT event_type, producer FROM recall_events WHERE invocation_id='{execution}' \
                         AND event_type IN ('invocation_completed', 'invocation_failed') ORDER BY producer, event_type"
                    )
                ),
                test_case
                    .expected_endings
                    .iter()
                    .map(|(kind, producer)| vec![
                        RecallValue::Text((*kind).into()),
                        RecallValue::Text((*producer).into())
                    ])
                    .collect::<Vec<_>>(),
                "{}: the target holds the endings the server and the worker stored, and none for a killed or lost worker",
                test_case.description
            );
            let shown = format!(
                "SELECT status, CASE WHEN duration_ms IS NULL THEN 'none' \
                 WHEN duration_ms < 60000 THEN 'from start' ELSE 'from claim' END \
                 FROM invocations WHERE invocation_id='{execution}'"
            );
            let expected_shown = vec![vec![
                RecallValue::Text(test_case.expected_status.into()),
                RecallValue::Text(test_case.expected_duration.into()),
            ]];
            for read in ["first", "second"] {
                assert_eq!(
                    cells(&target, &shown),
                    expected_shown,
                    "{}: the {read} read shows the server's outcome, timed from the invocation's start",
                    test_case.description
                );
            }
            assert_eq!(
                cells(
                    &target,
                    &format!(
                        "SELECT COUNT(*) FROM recall_events WHERE invocation_id='{execution}' \
                         AND producer='sqlbuild'"
                    )
                ),
                vec![vec![RecallValue::Integer(
                    i64::try_from(
                        worker_events
                            + test_case
                                .late_events
                                .iter()
                                .map(|(_, count, _)| count)
                                .sum::<usize>()
                    )
                    .expect("count")
                )]],
                "{}: every stored event arrives once",
                test_case.description
            );
            stop_api(api).await;
            holder.abort();
            close_test_store(fixture).await;
        });
    }
}
