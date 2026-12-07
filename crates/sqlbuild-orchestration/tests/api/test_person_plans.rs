//! A person's plan is frozen like an ad-hoc build, queued as location work and read only by them.

use std::collections::BTreeMap;

use serde_json::json;
use sqlbuild_core::plan_display::main::detach_model_diffs::detach_model_diffs;
use uuid::Uuid;

use crate::api::tests::plans_helpers::{
    ask, claim_when, drive_location, late_reports_fenced, person, plan_failure, plan_request,
    register_instance, run_rows, writer_hold_end,
};
use crate::api::tests::test_types::{
    GroupPlanTestCase, JobPlanTestCase, PlanDiffTestCase, PlanLoadFailureTestCase, PlanTestCase,
    PlanTimingsReadTestCase, StalledPlanTestCase, StalledWatchdogTestCase, WriterHoldStallTestCase,
};
use crate::api::tests::work_helpers::execute;
use crate::authorization::main::people::bootstrap_user::bootstrap_user;
use crate::credentials::models::{AuditContext, BuiltinRole};
use crate::credentials::tests::location_helpers::create_location;
use crate::health::models::ServerHealth;
use crate::platform::_helpers::maintenance::retention::retain;
use crate::platform::_helpers::maintenance::watchdog::scan_health;
use crate::platform::main::health::report_location_health::report_location_health;
use crate::platform::main::person_reads::read_person_plan::read_person_plan;
use crate::platform::main::person_reads::read_person_plan_diff::read_person_plan_diff;
use crate::platform::main::person_reads::read_person_plan_rows::read_person_plan_rows;
use crate::platform::main::person_reads::read_person_plan_summary::read_person_plan_summary;
use crate::platform::main::work::claim_location_work::claim_location_work;
use crate::platform::main::work::complete_location_work::complete_location_work;
use crate::platform::main::work::read_location_work::read_location_work;
use crate::platform::main::work::report_work_progress::report_work_progress;
use crate::platform::main::work::request_location_work::request_location_work;
use crate::platform::models::{
    LocationHealth, LocationHealthReport, LocationWork, LocationWorkOutcome, LocationWorkProgress,
    LocationWorkRequest, LocationWorkResult, PlanJob, PlanModelDiff, PlanRequest, PlanRowSection,
    PlanRowsQuery, PlanTimingStep, PlanTimings, WorkProgress,
};
use crate::runs::main::requests::request_person_run::request_person_run;
use crate::runs::models::{JobRunRequest, PersonRunRequest, RunCommand, RunRequest};
use crate::runs::tests::helpers::{group_snapshot, json_column, rows, snapshot};
use crate::runs::tests::test_types::ExactKeyPlanner;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store::errors::ControlError;
use crate::store::main::begin::begin;
use crate::store::main::commit::commit;
use crate::store::main::migrate_store::migrate_store;
use crate::store::main::open_store::open_store;
use crate::store::models::{Parameter, TransactionMode};
use crate::store::tests::clock_helpers::{set_database_clock, with_database_clock};
use crate::store::tests::store_helpers::{close_store, close_test_store, open_test_store, run};
use crate::store::tests::store_test_types::Backend;

#[test]
fn given_person_plans_when_requested_claimed_and_read_then_they_stay_location_work_for_their_requester()
 {
    let test_cases = [
        PlanTestCase {
            description: "SQLite plans",
            backend: Backend::Sqlite,
            fresh: true,
            reused_from: None,
            expected_selection: &["customers", "orders"],
            expected_warning: "connect failed: db_password=[REDACTED]",
        },
        PlanTestCase {
            description: "PostgreSQL plans",
            backend: Backend::Postgres,
            fresh: false,
            reused_from: Some("2026-01-02T03:04:05Z"),
            expected_selection: &["customers", "orders"],
            expected_warning: "connect failed: db_password=[REDACTED]",
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let context = AuditContext {
                actor: "control-store-owner".into(),
                granting_role: "control-store-owner".into(),
                request_id: Uuid::now_v7(),
                ip_address: Some(std::net::Ipv4Addr::LOCALHOST.into()),
            };
            let admin = bootstrap_user(store, &context, "orders-admin")
                .await
                .expect("bootstrap");
            let location = create_location(store, "orders", "test-owner")
                .await
                .expect("location");
            publish_snapshot(store, &snapshot(location))
                .await
                .expect("publish");
            let owner = (&context, admin);
            let viewer = person(
                store,
                owner,
                ("orders-viewer", location),
                &[BuiltinRole::Viewer],
            )
            .await;
            let developer = person(
                store,
                owner,
                ("orders-developer", location),
                &[BuiltinRole::Developer],
            )
            .await;
            let analyst = person(
                store,
                owner,
                ("orders-analyst", location),
                &[BuiltinRole::Viewer],
            )
            .await;
            let auditor = person(
                store,
                owner,
                ("orders-auditor", location),
                &[BuiltinRole::Viewer],
            )
            .await;
            let outsider = person(store, owner, ("orders-outsider", location), &[]).await;
            let first = PlanRequest {
                fresh: test_case.fresh,
                ..plan_request(&[
                    "build",
                    "customers",
                    "orders",
                    "--full-refresh",
                    "--warehouse",
                    "WH_PLAN",
                ])
            };

            let silent = ask(store, (&context, viewer), location, &first).await;
            assert!(
                matches!(&silent, Err(ControlError::Invalid(message)) if message.contains("sqb location serve")),
                "{description}: no live location, got {silent:?}",
                description = test_case.description
            );
            let poll = register_instance(store, location).await;
            assert!(
                matches!(
                    ask(store, (&context, outsider), location, &first).await,
                    Err(ControlError::Denied { .. })
                ),
                "{description}: view is required",
                description = test_case.description
            );
            assert!(
                matches!(
                    ask(store, (&context, viewer), location, &plan_request(&["seed", "customers"])).await,
                    Err(ControlError::Invalid(message)) if message.contains("cannot be planned")
                ),
                "{description}: only builds are planned",
                description = test_case.description
            );
            assert!(
                matches!(
                    ask(store, (&context, viewer), location, &plan_request(&["load", "--select", "customers"])).await,
                    Err(ControlError::Invalid(message)) if message.contains("cannot be planned")
                ),
                "{description}: a load is not a build preview",
                description = test_case.description
            );
            assert!(
                matches!(
                    ask(
                        store,
                        (&context, viewer),
                        location,
                        &plan_request(&["build", "orders", "--vars", r#"{"day": "7"}"#])
                    )
                    .await,
                    Err(ControlError::Denied { .. })
                ),
                "{description}: variables change the compile, so planning with them needs run.vars",
                description = test_case.description
            );
            assert!(
                matches!(
                    ask(
                        store,
                        (&context, viewer),
                        location,
                        &plan_request(&["janitor"])
                    )
                    .await,
                    Err(ControlError::Denied { .. })
                ),
                "{description}: a janitor's plan reads the live warehouse, so it needs run.janitor",
                description = test_case.description
            );
            assert!(
                ask(store, (&context, viewer), location, &first)
                    .await
                    .expect("viewer plans"),
                "{description}: a viewer may plan",
                description = test_case.description
            );
            assert!(
                !ask(store, (&context, viewer), location, &first)
                    .await
                    .expect("idempotent retry"),
                "{description}: a retry queues nothing",
                description = test_case.description
            );
            let altered = PlanRequest {
                command: vec!["build".into(), "inventory".into()],
                ..first.clone()
            };
            assert!(
                ask(store, (&context, viewer), location, &altered)
                    .await
                    .is_err(),
                "{description}: a request ID cannot carry another command",
                description = test_case.description
            );
            let refreshed = PlanRequest {
                fresh: !first.fresh,
                ..first.clone()
            };
            assert!(
                ask(store, (&context, viewer), location, &refreshed)
                    .await
                    .is_err(),
                "{description}: a request ID cannot change whether it plans again",
                description = test_case.description
            );
            assert!(
                ask(store, (&context, developer), location, &first)
                    .await
                    .is_err(),
                "{description}: a request ID cannot carry another actor",
                description = test_case.description
            );
            assert!(
                matches!(
                    ask(store, (&context, viewer), location, &plan_request(&["build", "inventory"])).await,
                    Err(ControlError::Invalid(message)) if message.contains("still running")
                ),
                "{description}: one unfinished plan per person",
                description = test_case.description
            );
            for queued in [developer, analyst, auditor] {
                assert!(
                    ask(
                        store,
                        (&context, queued),
                        location,
                        &plan_request(&["build", "products"])
                    )
                    .await
                    .expect("queue has room"),
                    "{description}: queue has room",
                    description = test_case.description
                );
            }
            assert!(
                matches!(
                    ask(store, (&context, admin), location, &plan_request(&["build", "products", "--vars", r#"{"day": "7"}"#])).await,
                    Err(ControlError::Invalid(message)) if message.contains("already waiting")
                ),
                "{description}: an admin may plan with variables, up to four plans per target",
                description = test_case.description
            );
            let direct = LocationWorkRequest {
                request_id: Uuid::now_v7(),
                location_id: location,
                target: "development".into(),
                reason: "plan".into(),
                work: LocationWork::Plan {
                    command: vec!["build".into(), "orders".into()],
                    selection: ["orders".to_owned()].into(),
                    settings: Default::default(),
                    fresh: false,
                    jobs: Default::default(),
                    given: Default::default(),
                    members: Vec::new(),
                    previews: RunCommand::Build,
                    job: None,
                },
            };
            assert!(
                request_location_work(store, (&context, None), &direct)
                    .await
                    .is_err(),
                "{description}: plans only come from a person's frozen command",
                description = test_case.description
            );
            let connection = LocationWorkRequest {
                request_id: Uuid::now_v7(),
                location_id: location,
                target: "development".into(),
                reason: "Check orders connectivity".into(),
                work: LocationWork::CheckConnection {},
            };
            request_location_work(store, (&context, None), &connection)
                .await
                .expect("connection test");
            let claimed = claim_location_work(store, location, &poll)
                .await
                .expect("claim")
                .expect("work");
            assert_eq!(
                claimed.request.request_id,
                connection.request_id,
                "{description}: other location work goes before plans",
                description = test_case.description
            );
            complete_location_work(
                store,
                (location, connection.request_id),
                &LocationWorkResult {
                    claim_id: claimed.claim_id,
                    session_id: poll.session_id,
                    outcome: LocationWorkOutcome::Connection { healthy: true },
                },
            )
            .await
            .expect("complete connection");
            let claimed = claim_location_work(store, location, &poll)
                .await
                .expect("claim")
                .expect("plan");
            assert_eq!(
                claimed.request.request_id,
                first.request_id,
                "{description}",
                description = test_case.description
            );
            let LocationWork::Plan {
                selection,
                settings,
                fresh,
                ..
            } = &claimed.request.work
            else {
                panic!(
                    "{description}: plan work",
                    description = test_case.description
                )
            };
            assert_eq!(
                *fresh,
                test_case.fresh,
                "{description}: the location sees whether to plan again",
                description = test_case.description
            );
            assert_eq!(
                selection.iter().map(String::as_str).collect::<Vec<_>>(),
                test_case.expected_selection,
                "{description}",
                description = test_case.description
            );
            assert_eq!(
                settings["full_refresh"],
                json!(true),
                "{description}",
                description = test_case.description
            );
            assert!(
                !settings.contains_key("warehouse"),
                "{description}: a plan never takes a named warehouse",
                description = test_case.description
            );
            let lease = (claimed.lease_expires_at - chrono::Utc::now()).num_seconds();
            assert!(
                (240..=300).contains(&lease),
                "{description}: plan lease {lease}",
                description = test_case.description
            );
            assert_eq!(
                run_rows(store).await,
                0,
                "{description}: a plan is never a run",
                description = test_case.description
            );

            let complete = |document: serde_json::Value| LocationWorkResult {
                claim_id: claimed.claim_id,
                session_id: poll.session_id,
                outcome: LocationWorkOutcome::Plan {
                    document,
                    diffs: BTreeMap::new(),
                },
            };
            for invalid in [
                json!(["models"]),
                json!({"selected_count": 1}),
                json!({"models": "x".repeat(9 * 1024 * 1024)}),
            ] {
                assert!(
                    complete_location_work(store, (location, first.request_id), &complete(invalid))
                        .await
                        .is_err(),
                    "{description}: shape and size are checked",
                    description = test_case.description
                );
            }
            let document = json!({
                "models": [{"name": "orders", "action": "create_table", "reason": "first_run", "query_diff": ["-SELECT 1", "+SELECT 2"], "config_diff": ["-a", "+b"]},
                    {"name": "customers", "action": "create_view", "reason": "no_change", "config_diff": ["-a", "+b"],
                        "config_change": "full_refresh true → false"}],
                "warnings": [{"severity": "warning", "message": "connect failed: db_password=orders-pass"}],
                "python_nodes": [{"name": "orders_export", "identity_diff": {"source_diff": ["-a", "+b"]}}],
                "timings": {"total_seconds": 1.5, "steps": [{"name": "Reading warehouse state", "seconds": 1.0}, {"name": "Other", "seconds": 0.5}], "planned_from": "synced_state",
                    "reused_from": test_case.reused_from, "work": {"plan_model_entries": 2}},
            });
            assert!(
                complete_location_work(
                    store,
                    (location, first.request_id),
                    &complete(document.clone())
                )
                .await
                .expect("complete plan"),
                "{description}",
                description = test_case.description
            );
            assert!(
                !complete_location_work(store, (location, first.request_id), &complete(document))
                    .await
                    .expect("same result retried after redaction"),
                "{description}",
                description = test_case.description
            );

            let read = |reader: Uuid| {
                read_person_plan(
                    store,
                    (&context, reader),
                    (location, "development", first.request_id),
                )
            };
            let record = read(viewer).await.expect("read").expect("own plan");
            let Some(LocationWorkOutcome::Plan { document, .. }) =
                record.result_json.map(|result| result.outcome)
            else {
                panic!(
                    "{description}: plan result",
                    description = test_case.description
                )
            };
            assert_eq!(
                document["warnings"][0]["message"],
                json!(test_case.expected_warning),
                "{description}",
                description = test_case.description
            );
            assert_eq!(
                document["models"][0]["reason"],
                json!("first_run"),
                "{description}",
                description = test_case.description
            );
            assert!(
                document["python_nodes"][0].get("identity_diff").is_none()
                    && document["models"][0].get("query_diff").is_none()
                    && document["models"][0].get("config_diff").is_none(),
                "{description}: viewers lack view.sql",
                description = test_case.description
            );
            let plan = (location, "development", first.request_id);
            let summary = read_person_plan_summary(store, (&context, viewer), plan)
                .await
                .expect("summary")
                .expect("own plan");
            assert_eq!(
                summary.timings,
                Some(PlanTimings {
                    total_seconds: 1.5,
                    steps: vec![
                        PlanTimingStep {
                            name: "Reading warehouse state".to_owned(),
                            seconds: 1.0,
                        },
                        PlanTimingStep {
                            name: "Other".to_owned(),
                            seconds: 0.5,
                        },
                    ],
                    planned_from: "synced_state".to_owned(),
                    reused_from: test_case
                        .reused_from
                        .map(|at| at.parse().expect("reused_from")),
                    work: BTreeMap::from([("plan_model_entries".to_owned(), 2)]),
                }),
                "{description}: typed plan timings, with when a reused plan was made and the work it did",
                description = test_case.description
            );
            let Some(LocationWorkOutcome::Plan {
                document: summary, ..
            }) = summary.outcome
            else {
                panic!(
                    "{description}: plan summary",
                    description = test_case.description
                )
            };
            let rows = |reader: Uuid, offset: usize| {
                read_person_plan_rows(
                    store,
                    (&context, reader),
                    plan,
                    PlanRowsQuery {
                        section: PlanRowSection::RoutineModels,
                        offset: Some(offset),
                        limit: Some(1),
                        name: None,
                        member: None,
                    },
                )
            };
            let page = rows(viewer, 0).await.expect("rows").expect("planned");
            assert_eq!(
                (
                    summary["models"].as_array().map(Vec::len),
                    summary["models"][0].get("query_diff").is_none(),
                    summary["built_model_names"].clone(),
                    summary["pages"].clone(),
                    page.total,
                    page.rows.first().map(|row| row["name"].clone()),
                    page.rows.first().map(|row| row.get("config_diff").is_none()
                        && row.get("config_change").is_none()),
                    rows(viewer, 1)
                        .await
                        .expect("rows")
                        .map(|page| page.rows.len()),
                ),
                (
                    Some(0),
                    true,
                    serde_json::Value::Null,
                    json!({"first_run": 1, "routine_models": 1, "python_nodes": 1, "warnings": 1}),
                    1,
                    Some(json!("customers")),
                    Some(true),
                    Some(0),
                ),
                "{description}: the summary counts each section and carries no rows; pages leave diffs out",
                description = test_case.description
            );
            assert!(
                read_person_plan_diff(store, (&context, viewer), (plan, (None, "orders")))
                    .await
                    .expect("diff")
                    .is_none(),
                "{description}: no diff without view.sql",
                description = test_case.description
            );
            assert!(
                read(developer).await.expect("read").is_none()
                    && read_person_plan_summary(store, (&context, developer), plan)
                        .await
                        .expect("summary")
                        .is_none()
                    && rows(developer, 0).await.expect("rows").is_none(),
                "{description}: only the requester reads a plan",
                description = test_case.description
            );
            assert!(
                matches!(read(outsider).await, Err(ControlError::Denied { .. })),
                "{description}: view is required to read",
                description = test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_plan_whose_document_left_diffs_out_when_read_then_pages_count_them_and_each_diff_is_served_on_demand()
 {
    let test_cases = [
        PlanDiffTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_detached_diff: &["-select  id", "+select id"],
        },
        PlanDiffTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_detached_diff: &["-select  id", "+select id"],
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let context = AuditContext {
                actor: "control-store-owner".into(),
                granting_role: "control-store-owner".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            let admin = bootstrap_user(store, &context, "orders-admin")
                .await
                .expect("bootstrap");
            let location = create_location(store, "orders", "test-owner")
                .await
                .expect("location");
            publish_snapshot(store, &snapshot(location))
                .await
                .expect("publish");
            let poll = register_instance(store, location).await;
            let request = plan_request(&["build", "orders", "customers"]);
            ask(store, (&context, admin), location, &request)
                .await
                .expect("plan");
            let claimed = claim_location_work(store, location, &poll)
                .await
                .expect("claim")
                .expect("plan work");
            let models: Vec<serde_json::Value> = (0..450)
                .map(|index| {
                    json!({"name": format!("orders_{index:03}"), "action": "create_table",
                    "reason": "query_changed", "query_diff": ["-select  id", "+select id"]})
                })
                .chain([
                    json!({"name": "totals", "action": "create_table", "reason": "config_changed",
                    "config_diff": ["-  \"full_refresh\": true,", "+  \"full_refresh\": false,"]}),
                    json!({"name": "customers", "action": "create_view", "reason": "config_changed",
                    "config_diff": ["-a", "+b"]}),
                ])
                .collect();
            let (document, detached) =
                detach_model_diffs(json!({"models": models, "warnings": []}));
            let diffs: BTreeMap<String, PlanModelDiff> =
                serde_json::from_value(json!(detached)).expect("diffs");
            let result = LocationWorkResult {
                claim_id: claimed.claim_id,
                session_id: poll.session_id,
                outcome: LocationWorkOutcome::Plan { document, diffs },
            };
            assert!(
                complete_location_work(store, (location, request.request_id), &result)
                    .await
                    .expect("complete"),
                "{}: the plan and its detached diffs are stored",
                test_case.description
            );
            assert!(
                !complete_location_work(store, (location, request.request_id), &result)
                    .await
                    .expect("retry"),
                "{}: a retried completion stores nothing twice",
                test_case.description
            );
            let plan = (location, "development", request.request_id);
            let reader = (&context, admin);
            let page = |section: PlanRowSection, name: Option<&str>| {
                read_person_plan_rows(
                    store,
                    reader,
                    plan,
                    PlanRowsQuery {
                        section,
                        offset: Some(0),
                        limit: Some(50),
                        name: name.map(str::to_owned),
                        member: None,
                    },
                )
            };

            let changed = page(PlanRowSection::QueryChanged, None)
                .await
                .expect("rows")
                .expect("planned");
            let found = page(PlanRowSection::QueryChanged, Some("ORDERS_44"))
                .await
                .expect("rows")
                .expect("planned");
            let detached_diff = read_person_plan_diff(store, reader, (plan, (None, "orders_123")))
                .await
                .expect("diff");
            let config_diff = read_person_plan_diff(store, reader, (plan, (None, "customers")))
                .await
                .expect("diff");
            let missing = read_person_plan_diff(store, reader, (plan, (None, "nowhere")))
                .await
                .expect("diff");
            let stored = read_person_plan(store, reader, plan)
                .await
                .expect("plan")
                .expect("own plan");

            assert_eq!(
                (
                    (
                        changed.total,
                        changed.rows.len(),
                        changed.rows[0]["diff_stats"].clone()
                    ),
                    (found.total, found.section_total),
                    detached_diff.map(|read| read.diff.query_diff),
                    config_diff.map(|read| read.diff.config_diff),
                    missing,
                    stored.result_json.map(|result| matches!(
                        result.outcome,
                        LocationWorkOutcome::Plan { diffs, .. } if diffs.is_empty()
                    )),
                ),
                (
                    (
                        450,
                        50,
                        json!({"query": {"added": 1, "removed": 1, "whitespace_only": true}})
                    ),
                    (10, 450),
                    Some(Some(
                        test_case
                            .expected_detached_diff
                            .iter()
                            .map(|line| (*line).to_owned())
                            .collect()
                    )),
                    Some(Some(vec!["-a".to_owned(), "+b".to_owned()])),
                    None,
                    Some(true),
                ),
                "{}: pages count the left-out diffs, each diff reads from where it was stored apart, \
                 and the stored plan never carries them",
                test_case.description
            );
            let config_changes: Vec<(serde_json::Value, Option<serde_json::Value>)> =
                page(PlanRowSection::ConfigChanged, None)
                    .await
                    .expect("rows")
                    .expect("planned")
                    .rows
                    .iter()
                    .map(|row| (row["name"].clone(), row.get("config_change").cloned()))
                    .collect();
            assert_eq!(
                config_changes,
                [
                    (json!("totals"), Some(json!("full_refresh true → false"))),
                    (json!("customers"), None),
                ],
                "{}: a short config change reads in words without its diff",
                test_case.description
            );
            execute(
                store,
                "UPDATE sqb_location_work SET expires_at='2000-01-01T00:00:00Z'",
            )
            .await;
            retain(store, Default::default(), &[])
                .await
                .expect("retention pass");
            assert_eq!(
                (
                    read_person_plan(store, reader, plan)
                        .await
                        .expect("plan")
                        .is_none(),
                    read_person_plan_diff(store, reader, (plan, (None, "orders_123")))
                        .await
                        .expect("diff")
                        .is_none(),
                ),
                (true, true),
                "{}: an expired plan goes with the diffs it stored apart",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_plan_with_timings_when_its_summary_is_read_then_timings_of_another_shape_are_an_error() {
    let test_cases = [
        PlanTimingsReadTestCase {
            description: "a reused plan's timings say when it was made",
            timings: json!({"total_seconds": 1.5, "steps": [], "planned_from": "synced_state",
                "reused_from": "2026-01-02T03:04:05Z"}),
            expected_read: true,
        },
        PlanTimingsReadTestCase {
            description: "timings of another shape fail the read rather than vanish",
            timings: json!({"total_seconds": 1.5, "steps": [], "planned_from": "synced_state",
                "reused": true}),
            expected_read: false,
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(Backend::Sqlite).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let context = AuditContext {
                actor: "control-store-owner".into(),
                granting_role: "control-store-owner".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            let admin = bootstrap_user(store, &context, "orders-admin")
                .await
                .expect("bootstrap");
            let location = create_location(store, "orders", "test-owner")
                .await
                .expect("location");
            publish_snapshot(store, &snapshot(location))
                .await
                .expect("publish");
            let poll = register_instance(store, location).await;
            let request = plan_request(&["build", "orders"]);
            ask(store, (&context, admin), location, &request)
                .await
                .expect("plan");
            let claimed = claim_location_work(store, location, &poll)
                .await
                .expect("claim")
                .expect("plan work");
            let result = LocationWorkResult {
                claim_id: claimed.claim_id,
                session_id: poll.session_id,
                outcome: LocationWorkOutcome::Plan {
                    document: json!({"models": [], "timings": test_case.timings}),
                    diffs: BTreeMap::new(),
                },
            };
            complete_location_work(store, (location, request.request_id), &result)
                .await
                .expect("complete");
            let plan = (location, "development", request.request_id);
            assert_eq!(
                read_person_plan_summary(store, (&context, admin), plan)
                    .await
                    .is_ok(),
                test_case.expected_read,
                "{}",
                test_case.description
            );
        });
    }
}

#[test]
fn given_a_location_whose_load_fails_when_planning_then_waiting_and_new_plans_fail_with_its_error()
{
    let test_cases = [
        PlanLoadFailureTestCase {
            description: "SQLite, the load error reported",
            backend: Backend::Sqlite,
            load_error: Some("job loaders_job: path selectors require an explicit root"),
            expected_message: "the location can't load the current code, so it can't plan: job loaders_job: path selectors require an explicit root",
        },
        PlanLoadFailureTestCase {
            description: "PostgreSQL, from a location that reports no error",
            backend: Backend::Postgres,
            load_error: None,
            expected_message: "the location can't load the current code, so it can't plan: the location's output has the error",
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let context = AuditContext {
                actor: "control-store-owner".into(),
                granting_role: "control-store-owner".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            let admin = bootstrap_user(store, &context, "orders-admin")
                .await
                .expect("bootstrap");
            let location = create_location(store, "orders", "test-owner")
                .await
                .expect("location");
            publish_snapshot(store, &snapshot(location))
                .await
                .expect("publish");
            let viewer = person(
                store,
                (&context, admin),
                ("orders-viewer", location),
                &[BuiltinRole::Viewer],
            )
            .await;
            let poll = register_instance(store, location).await;
            let waiting = plan_request(&["build", "customers"]);
            assert_eq!(
                ask(store, (&context, viewer), location, &waiting)
                    .await
                    .ok(),
                Some(true),
                "{}: a plan waits while the location loads",
                test_case.description
            );
            let reported = |health: LocationHealth| LocationHealthReport {
                event_id: Uuid::now_v7(),
                session_id: poll.session_id,
                target: "development".into(),
                health,
            };
            report_location_health(
                store,
                location,
                &reported(LocationHealth::CompileFailed {
                    generation: 2,
                    rules: None,
                    error: test_case.load_error.map(str::to_owned),
                }),
            )
            .await
            .expect("failed load");
            let answered = read_person_plan(
                store,
                (&context, viewer),
                (location, "development", waiting.request_id),
            )
            .await
            .expect("read plan")
            .and_then(|record| record.result_json);
            let Some(LocationWorkOutcome::Plan { document, .. }) =
                answered.map(|result| result.outcome)
            else {
                panic!("{}: the waiting plan failed", test_case.description);
            };
            assert_eq!(
                document["error"]["message"], test_case.expected_message,
                "{}: the waiting plan carries the load error",
                test_case.description
            );
            let refused = ask(
                store,
                (&context, viewer),
                location,
                &plan_request(&["build", "orders"]),
            )
            .await;
            assert!(
                matches!(&refused, Err(ControlError::Invalid(message)) if message == test_case.expected_message),
                "{}: a new plan fails at once, got {refused:?}",
                test_case.description
            );
            report_location_health(
                store,
                location,
                &reported(LocationHealth::Connection {
                    generation: 1,
                    healthy: true,
                    trigger: None,
                    elapsed_millis: None,
                }),
            )
            .await
            .expect("publication");
            assert_eq!(
                ask(
                    store,
                    (&context, viewer),
                    location,
                    &plan_request(&["build", "orders"])
                )
                .await
                .ok(),
                Some(true),
                "{}: once a load publishes, plans are accepted again",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_plan_whose_location_stops_reporting_when_read_then_it_fails_at_its_limit_and_frees_the_queue()
 {
    let planning = "Planning in the project interpreter";
    let test_cases = [
        StalledPlanTestCase {
            description: "SQLite, progress stops while check-ins continue",
            backend: Backend::Sqlite,
            claimed: true,
            progress_until: Some(0),
            check_ins_until: Some(60),
            pending_at: 25,
            expected_step: Some(planning),
            expected_failure: Some((
                35,
                "The location stopped reporting progress on this plan for over 30 seconds (last step: Planning in the project interpreter); plan again.",
            )),
        },
        StalledPlanTestCase {
            description: "PostgreSQL, progress stops while check-ins continue",
            backend: Backend::Postgres,
            claimed: true,
            progress_until: Some(0),
            check_ins_until: Some(60),
            pending_at: 25,
            expected_step: Some(planning),
            expected_failure: Some((
                35,
                "The location stopped reporting progress on this plan for over 30 seconds (last step: Planning in the project interpreter); plan again.",
            )),
        },
        StalledPlanTestCase {
            description: "SQLite, a location that never reports progress falls silent",
            backend: Backend::Sqlite,
            claimed: true,
            progress_until: None,
            check_ins_until: Some(0),
            pending_at: 85,
            expected_step: None,
            expected_failure: Some((
                95,
                "The location that took this plan has not checked in for over 90 seconds; plan again.",
            )),
        },
        StalledPlanTestCase {
            description: "SQLite, nobody claims it and every instance falls silent",
            backend: Backend::Sqlite,
            claimed: false,
            progress_until: None,
            check_ins_until: Some(0),
            pending_at: 85,
            expected_step: Some("Waiting for the location to take it"),
            expected_failure: Some((
                95,
                "No sqb location serve has checked in for over 90 seconds, so nothing took this plan; start it and plan again.",
            )),
        },
        StalledPlanTestCase {
            description: "SQLite, healthy progress and 30-second check-ins never fail",
            backend: Backend::Sqlite,
            claimed: true,
            progress_until: Some(240),
            check_ins_until: Some(240),
            pending_at: 240,
            expected_step: Some(planning),
            expected_failure: None,
        },
        StalledPlanTestCase {
            description: "SQLite, a location that never reports progress but keeps checking in",
            backend: Backend::Sqlite,
            claimed: true,
            progress_until: None,
            check_ins_until: Some(240),
            pending_at: 240,
            expected_step: None,
            expected_failure: None,
        },
    ];
    for test_case in test_cases {
        let start = chrono::Utc::now();
        run(with_database_clock(start, async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let context = AuditContext {
                actor: "control-store-owner".into(),
                granting_role: "control-store-owner".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            let admin = bootstrap_user(store, &context, "orders-admin")
                .await
                .expect("bootstrap");
            let location = create_location(store, "orders", "test-owner")
                .await
                .expect("location");
            publish_snapshot(store, &snapshot(location))
                .await
                .expect("publish");
            let viewer = person(
                store,
                (&context, admin),
                ("orders-viewer", location),
                &[BuiltinRole::Viewer],
            )
            .await;
            let poll = register_instance(store, location).await;
            let asked = plan_request(&["build", "customers"]);
            assert_eq!(
                ask(store, (&context, viewer), location, &asked).await.ok(),
                Some(true),
                "{}: the plan is accepted",
                test_case.description
            );
            let claim = claim_when(store, location, (&poll, test_case.claimed)).await;
            let progress = claim.as_ref().map(|claim| LocationWorkProgress {
                claim_id: claim.claim_id,
                session_id: poll.session_id,
                step: planning.into(),
            });
            let read = |at: i64| {
                set_database_clock(start + chrono::TimeDelta::seconds(at));
                read_person_plan_summary(
                    store,
                    (&context, viewer),
                    (location, "development", asked.request_id),
                )
            };
            let last: i64 = test_case
                .expected_failure
                .map_or(test_case.pending_at, |(at, _)| at);
            let schedule = (test_case.progress_until, test_case.check_ins_until);
            drive_location(
                store,
                (location, asked.request_id, start),
                (&poll, progress.as_ref()),
                (schedule.0, schedule.1, 0..=test_case.pending_at),
            )
            .await;
            let waiting = read(test_case.pending_at)
                .await
                .expect("read")
                .expect("plan");
            assert_eq!(
                (waiting.outcome, waiting.progress),
                (
                    None,
                    Some(WorkProgress {
                        step: test_case.expected_step.map(str::to_owned),
                        elapsed_seconds: test_case.pending_at,
                    })
                ),
                "{}: the plan still waits at {}s and reports its step and age",
                test_case.description,
                test_case.pending_at
            );
            drive_location(
                store,
                (location, asked.request_id, start),
                (&poll, progress.as_ref()),
                (schedule.0, schedule.1, test_case.pending_at + 5..=last),
            )
            .await;
            let Some((at, expected_message)) = test_case.expected_failure else {
                close_test_store(fixture).await;
                return;
            };
            let failed = read(at).await.expect("read").expect("plan");
            let Some(LocationWorkOutcome::Plan { document, .. }) = failed.outcome else {
                panic!("{}: the plan failed at {at}s", test_case.description);
            };
            assert_eq!(
                (&document["error"]["code"], &document["error"]["message"]),
                (&json!("location_silent"), &json!(expected_message)),
                "{}: the failure names why",
                test_case.description
            );
            assert_eq!(
                late_reports_fenced(
                    store,
                    (location, asked.request_id),
                    (claim.as_ref(), progress.as_ref())
                )
                .await,
                test_case.claimed.then_some(true),
                "{}: a late result and late progress are fenced",
                test_case.description
            );
            let returned = register_instance(store, location).await;
            assert!(
                read(at)
                    .await
                    .expect("read")
                    .expect("plan")
                    .outcome
                    .is_some(),
                "{}: a check-in after the silence leaves the plan failed",
                test_case.description
            );
            assert_eq!(
                late_reports_fenced(
                    store,
                    (location, asked.request_id),
                    (claim.as_ref(), progress.as_ref())
                )
                .await,
                test_case.claimed.then_some(true),
                "{}: once the failure is written, a late result and late progress are still fenced",
                test_case.description
            );
            assert_eq!(
                claim_location_work(store, location, &returned)
                    .await
                    .expect("claim"),
                None,
                "{}: nothing is left to take",
                test_case.description
            );
            assert_eq!(
                ask(
                    store,
                    (&context, viewer),
                    location,
                    &plan_request(&["build", "orders"])
                )
                .await
                .ok(),
                Some(true),
                "{}: the same person may plan again at once",
                test_case.description
            );
            close_test_store(fixture).await;
        }));
    }
}

#[test]
fn given_a_stalled_plan_nobody_reads_when_the_watchdog_scans_then_its_failure_is_written_and_a_check_in_keeps_it()
 {
    let test_cases = [
        StalledWatchdogTestCase {
            description: "SQLite, a plan nobody reads",
            backend: Backend::Sqlite,
            expected_code: "location_silent",
        },
        StalledWatchdogTestCase {
            description: "PostgreSQL, a plan nobody reads",
            backend: Backend::Postgres,
            expected_code: "location_silent",
        },
    ];
    for test_case in test_cases {
        let start = chrono::Utc::now();
        run(with_database_clock(start, async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let context = AuditContext {
                actor: "control-store-owner".into(),
                granting_role: "control-store-owner".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            let admin = bootstrap_user(store, &context, "orders-admin")
                .await
                .expect("bootstrap");
            let location = create_location(store, "orders", "test-owner")
                .await
                .expect("location");
            publish_snapshot(store, &snapshot(location))
                .await
                .expect("publish");
            let viewer = person(
                store,
                (&context, admin),
                ("orders-viewer", location),
                &[BuiltinRole::Viewer],
            )
            .await;
            register_instance(store, location).await;
            let asked = plan_request(&["build", "customers"]);
            assert_eq!(
                ask(store, (&context, viewer), location, &asked).await.ok(),
                Some(true),
                "{}: the plan is accepted",
                test_case.description
            );
            let stored = || async {
                let transaction = begin(store, TransactionMode::Read).await.expect("begin");
                let (transaction, work) = read_location_work(transaction, asked.request_id)
                    .await
                    .expect("work");
                commit(transaction).await.expect("commit");
                let work = work.expect("stored work");
                (work.record.completed_at, work.record.result_json)
            };
            let (_running, idle) = tokio::sync::watch::channel(false);
            set_database_clock(start + chrono::TimeDelta::seconds(85));
            scan_health(
                store,
                (
                    &ServerHealth::new("test", false),
                    crate::runs::models::RunLogRetention::default(),
                ),
                &idle,
            )
            .await
            .expect("scan while a location may still take it");
            assert_eq!(
                stored().await,
                (None, None),
                "{}: within the silence the plan waits",
                test_case.description
            );
            set_database_clock(start + chrono::TimeDelta::seconds(95));
            scan_health(
                store,
                (
                    &ServerHealth::new("test", false),
                    crate::runs::models::RunLogRetention::default(),
                ),
                &idle,
            )
            .await
            .expect("scan after the silence");
            let failed = stored().await;
            let Some(LocationWorkOutcome::Plan { document, .. }) =
                failed.1.as_ref().map(|result| &result.outcome)
            else {
                panic!(
                    "{}: the watchdog wrote a failed plan, got {failed:?}",
                    test_case.description
                );
            };
            assert_eq!(
                (failed.0.is_some(), &document["error"]["code"]),
                (true, &serde_json::json!(test_case.expected_code)),
                "{}: the watchdog wrote the failure",
                test_case.description
            );
            register_instance(store, location).await;
            assert_eq!(
                stored().await,
                failed,
                "{}: a later check-in leaves the written failure as it was",
                test_case.description
            );
            close_test_store(fixture).await;
        }));
    }
}

#[test]
fn given_a_writer_holding_the_store_past_the_limit_when_a_location_pings_through_it_then_only_a_silent_location_fails_after_it()
 {
    let planning = "Planning in the project interpreter";
    let silent = "The location stopped reporting progress on this plan for over 30 seconds (last step: Planning in the project interpreter); plan again.";
    let test_cases = [
        WriterHoldStallTestCase {
            description: "SQLite, a healthy location's ping waits out the hold",
            backend: Backend::Sqlite,
            pings: true,
            second_server: false,
            commits: true,
            expected_failure: None,
        },
        WriterHoldStallTestCase {
            description: "PostgreSQL, a healthy location's ping waits out the hold",
            backend: Backend::Postgres,
            pings: true,
            second_server: false,
            commits: true,
            expected_failure: None,
        },
        WriterHoldStallTestCase {
            description: "PostgreSQL, another server observes the hold and decides the stall",
            backend: Backend::Postgres,
            pings: true,
            second_server: true,
            commits: true,
            expected_failure: None,
        },
        WriterHoldStallTestCase {
            description: "SQLite, a location silent through the hold fails a limit after it",
            backend: Backend::Sqlite,
            pings: false,
            second_server: false,
            commits: true,
            expected_failure: Some(silent),
        },
        WriterHoldStallTestCase {
            description: "PostgreSQL, another server fails a location silent through the hold",
            backend: Backend::Postgres,
            pings: false,
            second_server: true,
            commits: true,
            expected_failure: Some(silent),
        },
        WriterHoldStallTestCase {
            description: "SQLite, a healthy location's ping waits out a hold that rolls back",
            backend: Backend::Sqlite,
            pings: true,
            second_server: false,
            commits: false,
            expected_failure: None,
        },
        WriterHoldStallTestCase {
            description: "PostgreSQL, a healthy location's ping waits out a hold that rolls back",
            backend: Backend::Postgres,
            pings: true,
            second_server: false,
            commits: false,
            expected_failure: None,
        },
    ];
    // Longer than the 5-second ping interval; the database clock jumps past the 30-second limit meanwhile.
    let hold = std::time::Duration::from_millis(6500);
    for test_case in test_cases {
        let start = chrono::Utc::now();
        run(with_database_clock(start, async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let other = futures_util::future::OptionFuture::from(
                test_case
                    .second_server
                    .then(|| open_store(&fixture.address)),
            )
            .await
            .transpose()
            .expect("a second server opens the store");
            let server = other.as_ref().unwrap_or(store);
            let context = AuditContext {
                actor: "control-store-owner".into(),
                granting_role: "control-store-owner".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            let admin = bootstrap_user(store, &context, "orders-admin")
                .await
                .expect("bootstrap");
            let location = create_location(store, "orders", "test-owner")
                .await
                .expect("location");
            publish_snapshot(store, &snapshot(location))
                .await
                .expect("publish");
            let viewer = person(
                store,
                (&context, admin),
                ("orders-viewer", location),
                &[BuiltinRole::Viewer],
            )
            .await;
            let poll = register_instance(store, location).await;
            let asked = plan_request(&["build", "customers"]);
            assert_eq!(
                ask(store, (&context, viewer), location, &asked).await.ok(),
                Some(true),
                "{}: the plan is accepted",
                test_case.description
            );
            let claim = claim_when(store, location, (&poll, true))
                .await
                .expect("claimed");
            let progress = LocationWorkProgress {
                claim_id: claim.claim_id,
                session_id: poll.session_id,
                step: planning.into(),
            };
            let pinging: Option<&LocationWorkProgress> = test_case.pings.then_some(&progress);
            let read = |at: i64| {
                set_database_clock(start + chrono::TimeDelta::seconds(at));
                read_person_plan_summary(
                    server,
                    (&context, viewer),
                    (location, "development", asked.request_id),
                )
            };
            drive_location(
                server,
                (location, asked.request_id, start),
                (&poll, Some(&progress)),
                (Some(0), Some(100), 0..=0),
            )
            .await;
            let holding = async {
                let transaction = begin(store, TransactionMode::Publish)
                    .await
                    .expect("a long publication takes the writer lock");
                tokio::time::sleep(hold).await;
                // An abandoned hold is dropped uncommitted, as a cancelled request drops it.
                let ended = futures_util::future::OptionFuture::from(
                    test_case.commits.then(|| commit(transaction)),
                )
                .await;
                assert!(
                    ended.is_none_or(|ended| ended.is_ok()),
                    "{}: the hold ends",
                    test_case.description
                );
            };
            let during = async {
                tokio::time::sleep(hold - std::time::Duration::from_millis(600)).await;
                let waiting = read(40).await.expect("read").expect("plan");
                let pinged = futures_util::future::OptionFuture::from(pinging.map(|progress| {
                    report_work_progress(server, (location, asked.request_id), progress)
                }))
                .await;
                (waiting.outcome, pinged.map(|pinged| pinged.ok()))
            };
            let ((), (waiting, pinged)) = tokio::join!(holding, during);
            assert_eq!(
                (waiting, pinged),
                (None, test_case.pings.then_some(Some(true))),
                "{}: 40 seconds past its last progress, mid-hold, the plan reads as waiting and the waiting ping lands",
                test_case.description
            );
            assert_eq!(
                writer_hold_end(server).await.map(|ended_at| (ended_at
                    - (start + chrono::TimeDelta::seconds(40)))
                .num_milliseconds()),
                Some(0),
                "{}: the hold's end is recorded on the database clock, read through the deciding server's handle",
                test_case.description
            );
            drive_location(
                server,
                (location, asked.request_id, start),
                (&poll, pinging),
                (Some(100), Some(100), 45..=65),
            )
            .await;
            assert_eq!(
                read(65).await.expect("read").expect("plan").outcome,
                None,
                "{}: within the limit after the hold ended, the plan still waits",
                test_case.description
            );
            drive_location(
                server,
                (location, asked.request_id, start),
                (&poll, pinging),
                (Some(100), Some(100), 70..=100),
            )
            .await;
            let finished = read(100).await.expect("read").expect("plan");
            assert_eq!(
                plan_failure(finished.outcome.as_ref()),
                test_case.expected_failure.map(str::to_owned),
                "{}: a healthy location's plan never fails; a silent one's fails once the limit passed the hold",
                test_case.description
            );
            futures_util::future::OptionFuture::from(other.map(close_store)).await;
            close_test_store(fixture).await;
        }));
    }
}

#[test]
fn given_a_group_plan_when_planned_and_read_then_each_member_is_planned_on_its_own_in_the_groups_order()
 {
    let test_cases = [
        GroupPlanTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_members: &[
                ("staging_job", 0, &["customers"]),
                ("stock_job", 0, &["inventory"]),
                ("marts_job", 1, &["orders"]),
            ],
            expected_member_error: "connect failed: db_password=[REDACTED]",
        },
        GroupPlanTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_members: &[
                ("staging_job", 0, &["customers"]),
                ("stock_job", 0, &["inventory"]),
                ("marts_job", 1, &["orders"]),
            ],
            expected_member_error: "connect failed: db_password=[REDACTED]",
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let context = AuditContext {
                actor: "control-store-owner".into(),
                granting_role: "control-store-owner".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            let admin = bootstrap_user(store, &context, "orders-admin")
                .await
                .expect("bootstrap");
            let location = create_location(store, "orders", "test-owner")
                .await
                .expect("location");
            let mut input = group_snapshot(
                location,
                &[
                    ("staging_job", "customers", &[]),
                    ("marts_job", "orders", &["staging_job"]),
                    ("stock_job", "inventory", &[]),
                ],
            );
            input.documents.get_mut("jobs").expect("jobs")["staging_job"]["settings"] =
                json!({"warehouse": "STAGING_XS"});
            input.documents.get_mut("jobs").expect("jobs")["marts_job"]["settings"] =
                json!({"warehouse": "MARTS_L"});
            publish_snapshot(store, &input).await.expect("publish");
            let poll = register_instance(store, location).await;
            let owner = (&context, admin);

            let single = plan_request(&["build", "job:marts_job"]);
            ask(store, owner, location, &single)
                .await
                .expect("plan one job");
            let claimed = claim_location_work(store, location, &poll)
                .await
                .expect("claim")
                .expect("job plan");
            let LocationWork::Plan { members, .. } = &claimed.request.work else {
                panic!(
                    "{description}: plan work",
                    description = test_case.description
                );
            };
            assert!(
                members.is_empty(),
                "{description}: one job is one plan",
                description = test_case.description
            );
            let finished = LocationWorkResult {
                claim_id: claimed.claim_id,
                session_id: poll.session_id,
                outcome: LocationWorkOutcome::Plan {
                    document: json!({"models": [], "warnings": []}),
                    diffs: BTreeMap::new(),
                },
            };
            complete_location_work(store, (location, single.request_id), &finished)
                .await
                .expect("complete one job");
            let single_rows = read_person_plan_rows(
                store,
                owner,
                (location, "development", single.request_id),
                PlanRowsQuery {
                    section: PlanRowSection::RoutineModels,
                    offset: None,
                    limit: None,
                    name: None,
                    member: Some("marts_job".into()),
                },
            )
            .await;
            assert!(
                matches!(single_rows, Err(ControlError::Invalid(message)) if message.contains("only a group's plan")),
                "{description}: a member of a plan that is not a group's is refused",
                description = test_case.description
            );

            let request = plan_request(&["build", "job:nightly_job_group"]);
            ask(store, owner, location, &request)
                .await
                .expect("plan group");
            let claimed = claim_location_work(store, location, &poll)
                .await
                .expect("claim")
                .expect("group plan");
            let LocationWork::Plan {
                selection, members, ..
            } = &claimed.request.work
            else {
                panic!(
                    "{description}: plan work",
                    description = test_case.description
                );
            };
            let planned: Vec<(&str, u32, Vec<&str>)> = members
                .iter()
                .map(|member| {
                    (
                        member.job.as_str(),
                        member.stage,
                        member.selection.iter().map(String::as_str).collect(),
                    )
                })
                .collect();
            let expected: Vec<(&str, u32, Vec<&str>)> = test_case
                .expected_members
                .iter()
                .map(|(job, stage, nodes)| (*job, *stage, nodes.to_vec()))
                .collect();
            assert_eq!(
                planned,
                expected,
                "{description}: each member alone, in the group's order",
                description = test_case.description
            );
            assert_eq!(
                selection.iter().map(String::as_str).collect::<Vec<_>>(),
                ["customers", "inventory", "orders"],
                "{description}: the request holds every member's nodes",
                description = test_case.description
            );

            let member_plan = |models: serde_json::Value| json!({"models": models, "warnings": []});
            let changed =
                json!([{"name": "orders", "action": "create_table", "reason": "query_changed"}]);
            let incomplete = LocationWorkResult {
                claim_id: claimed.claim_id,
                session_id: poll.session_id,
                outcome: LocationWorkOutcome::Plan {
                    document: json!({"members": [
                        {"job": "staging_job", "stage": 0, "document": member_plan(json!([]))},
                    ]}),
                    diffs: BTreeMap::new(),
                },
            };
            let stray = LocationWorkResult {
                claim_id: claimed.claim_id,
                session_id: poll.session_id,
                outcome: LocationWorkOutcome::Plan {
                    document: json!({"models": [], "members": [1]}),
                    diffs: BTreeMap::new(),
                },
            };
            assert!(
                complete_location_work(store, (location, request.request_id), &stray)
                    .await
                    .is_err(),
                "{description}: a malformed member is refused, not a crash",
                description = test_case.description
            );
            assert!(
                complete_location_work(store, (location, request.request_id), &incomplete)
                    .await
                    .is_err(),
                "{description}: a group plan answers every member",
                description = test_case.description
            );
            let diffs: BTreeMap<String, PlanModelDiff> = [(
                "marts_job\torders".to_owned(),
                PlanModelDiff {
                    query_diff: Some(vec!["-select 1".into(), "+select 2".into()]),
                    config_diff: None,
                },
            )]
            .into();
            let result = LocationWorkResult {
                claim_id: claimed.claim_id,
                session_id: poll.session_id,
                outcome: LocationWorkOutcome::Plan {
                    document: json!({"members": [
                        {"job": "staging_job", "stage": 0, "document": member_plan(json!([]))},
                        {"job": "stock_job", "stage": 0, "document":
                            {"error": {"code": "plan_failed", "message": "connect failed: db_password=orders-pass", "help": null}}},
                        {"job": "marts_job", "stage": 1, "document": member_plan(changed)},
                    ]}),
                    diffs,
                },
            };
            assert!(
                complete_location_work(store, (location, request.request_id), &result)
                    .await
                    .expect("complete group"),
                "{description}: the group plan is stored",
                description = test_case.description
            );
            let plan = (location, "development", request.request_id);

            let summary = read_person_plan_summary(store, owner, plan)
                .await
                .expect("summary")
                .expect("planned");
            let Some(LocationWorkOutcome::Plan { document, .. }) = summary.outcome else {
                panic!(
                    "{description}: a plan outcome",
                    description = test_case.description
                );
            };
            let members = document["members"].as_array().expect("members");
            assert_eq!(
                members
                    .iter()
                    .map(|member| (
                        member["job"].as_str().unwrap_or_default(),
                        member["stage"].as_u64().unwrap_or(9),
                        member.get("summary").is_some(),
                        member["error"]["message"].as_str(),
                    ))
                    .collect::<Vec<_>>(),
                [
                    ("staging_job", 0, true, None),
                    ("stock_job", 0, false, Some(test_case.expected_member_error)),
                    ("marts_job", 1, true, None),
                ],
                "{description}: each member's summary, or its failure",
                description = test_case.description
            );
            assert!(
                members[2]["summary"]["sections"]
                    .as_array()
                    .is_some_and(|sections| !sections.is_empty()),
                "{description}: a member's summary counts its sections, as a plan's does",
                description = test_case.description
            );

            let rows = |member: Option<&str>| {
                read_person_plan_rows(
                    store,
                    owner,
                    plan,
                    PlanRowsQuery {
                        section: PlanRowSection::QueryChanged,
                        offset: None,
                        limit: None,
                        name: None,
                        member: member.map(str::to_owned),
                    },
                )
            };
            let marts = rows(Some("marts_job"))
                .await
                .expect("rows")
                .expect("member");
            assert_eq!(
                (marts.total, marts.rows[0]["name"].as_str()),
                (1, Some("orders")),
                "{description}: a member's rows",
                description = test_case.description
            );
            let staging = rows(Some("staging_job"))
                .await
                .expect("rows")
                .expect("member");
            assert_eq!(
                staging.total,
                0,
                "{description}: another member's rows are its own",
                description = test_case.description
            );
            assert!(
                rows(Some("nobody")).await.expect("rows").is_none(),
                "{description}: no rows of a member the group lacks",
                description = test_case.description
            );
            assert!(
                matches!(rows(None).await, Err(ControlError::Invalid(message)) if message.contains("name the member")),
                "{description}: a group plan's rows name the member",
                description = test_case.description
            );

            let diff = read_person_plan_diff(store, owner, (plan, (Some("marts_job"), "orders")))
                .await
                .expect("diff")
                .expect("member diff");
            assert_eq!(
                (diff.model.as_str(), diff.diff.query_diff.as_deref()),
                (
                    "orders",
                    Some(&["-select 1".to_owned(), "+select 2".to_owned()][..])
                ),
                "{description}: a member's diff, under its model's name",
                description = test_case.description
            );
            assert!(
                read_person_plan_diff(store, owner, (plan, (Some("staging_job"), "orders")))
                    .await
                    .expect("diff")
                    .is_none(),
                "{description}: another member planned no diff of it",
                description = test_case.description
            );
            assert!(
                read_person_plan_diff(store, owner, (plan, (None, "orders")))
                    .await
                    .is_err(),
                "{description}: a group plan's diff names the member",
                description = test_case.description
            );
        });
    }
}

#[test]
fn given_a_clone_or_janitor_job_when_planned_and_launched_then_the_plan_freezes_exactly_what_the_launch_runs()
 {
    let clone = r#"{"clone": {"from": "production", "hard_copy": true}}"#;
    let janitor = r#"{"janitor": {"retention_days": 0}}"#;
    let test_cases = [
        JobPlanTestCase {
            description: "SQLite clone job copying data",
            backend: Backend::Sqlite,
            work: clone,
            expected_command: RunCommand::Clone,
            expected_settings: r#"{"from_target": "production", "hard_copy": true}"#,
        },
        JobPlanTestCase {
            description: "SQLite janitor job",
            backend: Backend::Sqlite,
            work: janitor,
            expected_command: RunCommand::Janitor,
            expected_settings: r#"{"auto_approve": true, "retention_days": 0}"#,
        },
        JobPlanTestCase {
            description: "PostgreSQL clone job copying data",
            backend: Backend::Postgres,
            work: clone,
            expected_command: RunCommand::Clone,
            expected_settings: r#"{"from_target": "production", "hard_copy": true}"#,
        },
        JobPlanTestCase {
            description: "PostgreSQL janitor job",
            backend: Backend::Postgres,
            work: janitor,
            expected_command: RunCommand::Janitor,
            expected_settings: r#"{"auto_approve": true, "retention_days": 0}"#,
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let context = AuditContext {
                actor: "control-store-owner".into(),
                granting_role: "control-store-owner".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            let admin = bootstrap_user(store, &context, "orders-admin")
                .await
                .expect("bootstrap");
            let location = create_location(store, "orders", "test-owner")
                .await
                .expect("location");
            let work: serde_json::Value = serde_json::from_str(test_case.work).expect("work");
            let selection = if test_case.expected_command == RunCommand::Clone {
                json!(["orders"])
            } else {
                json!([])
            };
            let mut input = snapshot(location);
            input.documents.insert(
                "jobs".into(),
                json!({"nightly_copy": {"description": "Copy or tidy", "selection": selection, "work": work}}),
            );
            publish_snapshot(store, &input).await.expect("publish");
            let poll = register_instance(store, location).await;
            let owner = (&context, admin);
            let job = PlanJob {
                job_key: "nightly_copy".into(),
                select: Vec::new(),
                exclude: Vec::new(),
            };
            let planned = PlanRequest {
                job: Some(job.clone()),
                ..plan_request(&[])
            };
            ask(store, owner, location, &planned)
                .await
                .expect("plan the job");
            let claimed = claim_location_work(store, location, &poll)
                .await
                .expect("claim")
                .expect("job plan");
            let LocationWork::Plan {
                selection,
                settings,
                previews,
                job: planned_job,
                ..
            } = &claimed.request.work
            else {
                panic!(
                    "{description}: plan work",
                    description = test_case.description
                );
            };
            let launch = JobRunRequest {
                run_id: Uuid::now_v7(),
                location_id: location,
                target: "development".into(),
                job_key: "nightly_copy".into(),
                reason: "Run what the plan showed".into(),
                priority: 0,
                window: None,
                full_refresh: false,
                select: Vec::new(),
                exclude: Vec::new(),
            };
            request_person_run(
                store,
                owner,
                PersonRunRequest::Job(&ExactKeyPlanner, &launch),
            )
            .await
            .expect("launch the job");
            let stored = rows(
                store,
                "SELECT request_json FROM sqb_runs WHERE run_id=$1",
                vec![Parameter::Id(launch.run_id)],
            )
            .await;
            let launched: RunRequest =
                serde_json::from_value(json_column(&stored[0]["request_json"])).expect("frozen");
            let expected_settings: BTreeMap<String, serde_json::Value> =
                serde_json::from_str(test_case.expected_settings).expect("settings");
            assert_eq!(
                (selection, settings, *previews),
                (&launched.selection, &launched.settings, launched.command),
                "{description}: the plan freezes the launch's own nodes, flags and command",
                description = test_case.description
            );
            assert_eq!(
                (launched.command, &launched.settings, planned_job.as_ref()),
                (test_case.expected_command, &expected_settings, Some(&job)),
                "{description}: the job's own flags, not a command's, reach the location",
                description = test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
