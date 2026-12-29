//! Real HTTP reads keep both location and target scope, including guessed nested resource IDs.

use crate::authorization::models::Action;
use crate::declarations::models::TriggerRecord;
use crate::runs::models::SqlRunHost;
use crate::scheduler::tests::contracts::ticks::helpers::{calendar_text, calendar_time};
use crate::warehouse_history::main::runs::read_person_run_statement_sql::read_person_run_statement_sql;
use crate::warehouse_history::main::runs::read_person_run_statements::read_person_run_statements;
use dagnet_auth::access::main::administrators::assign_builtin_role::assign_builtin_role;
use dagnet_auth::access::main::people::bootstrap_user::bootstrap_user;
use dagnet_auth::credentials::main::identities::create_principal::create_principal;
use dagnet_server::declarations::main::list_person_triggers::list_person_triggers;
use dagnet_server::runs::main::person::read_person_run_events::read_person_run_events;
use dagnet_server::runs::main::person::read_person_run_output::read_person_run_output;
use dagnet_server::snapshots::main::list_person_snapshots::list_person_snapshots;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{Parameter, TransactionMode};
use std::collections::BTreeMap;
use std::time::Duration;

use crate::declarations::main::triggers::change_trigger::change_trigger;
use dagnet_server::declarations::main::list_triggers::list_triggers;
use dagnet_server::scheduler::models::{TriggerChange, TriggerChangeRequest};

use crate::runs::models::{RunChange, RunChangeRequest};
use crate::runs::tests::helpers::request_run;
use crate::scheduler::tests::contracts::helpers::{acquire_lease, evaluate_trigger};
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use crate::store_recall::tests::helpers::publish_recall;
use crate::worker::main::connect_run_process::connect_run_process;
use chrono::Utc;
use dagnet_auth::access::models::BuiltinRole;
use dagnet_auth::access::models::RoleAssignmentRequest;
use dagnet_auth::credentials::main::tokens::issue_token::issue_token;
use dagnet_auth::credentials::main::tokens::revoke_token::revoke_token;
use dagnet_auth::credentials::models::{AuditContext, CredentialScope};
use dagnet_server::api::models::DefaultRole;
use dagnet_server::runs::main::execution::change_run::change_run;
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use dagnet_server::runs::models::RunAuthority;
use dagnet_server::runs::models::RunOutcome;
use dagnet_server::runs::models::RunReasonCode;
use reqwest::StatusCode;
use serde_json::json;
use sqlbuild_recall::records::main::output_row::output_row;
use sqlbuild_recall::records::models::{OutputStream, RowEnvelope};
use uuid::Uuid;

use crate::api::tests::helpers::{read_json, start_api, stop_api};
use crate::api::tests::output_helpers::chunk;
use crate::api::tests::recall_helpers::recall_contract;
use crate::api::tests::test_types::ApiReadTestCase;
use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::tests::helpers::{request, snapshot};
use dagnet_api::tls::main::client_builder::client_builder;
use dagnet_store::store::testing::with_database_clock;

#[test]
fn given_published_locations_and_scheduled_work_when_read_through_http_then_resources_and_histories_remain_scoped()
 {
    let test_cases = [
        ApiReadTestCase {
            description: "SQLite scoped HTTP reads",
            backend: Backend::Sqlite,
            expected_runs: 3,
            expected_ticks: 2,
        },
        ApiReadTestCase {
            description: "PostgreSQL scoped HTTP reads",
            backend: Backend::Postgres,
            expected_runs: 3,
            expected_ticks: 2,
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let location_id = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            let other = create_location(store, "inventory", "test-admin")
                .await
                .expect("other location");
            let mut input = snapshot(location_id);
            input.documents.insert(
                "jobs".into(),
                json!({"orders": {"description": "Build orders", "selection": ["orders"]}}),
            );
            input.documents.insert("triggers".into(), json!({"daily_orders": {"description": "Refresh orders", "job_key": "orders", "starts_at": calendar_text(0),
                "schedule": {"kind": "calendar", "times": [calendar_text(0), calendar_text(1), calendar_text(2), "2030-01-01T00:00:00Z"], "refresh_at": "2029-01-01T00:00:00Z"}}}));
            let published = publish_snapshot(store, &input)
                .await
                .expect("publish declarations");
            let trigger_id = list_triggers::<TriggerRecord>(store, location_id, "development")
                .await
                .expect("trigger")[0]
                .trigger_id;
            let mut foreign = input.clone();
            foreign.location_id = other;
            let foreign_snapshot = publish_snapshot(store, &foreign)
                .await
                .expect("publish other location");
            let foreign_trigger = list_triggers::<TriggerRecord>(store, other, "development")
                .await
                .expect("foreign trigger")[0]
                .trigger_id;
            let foreign_run = request(
                (other, foreign_snapshot.snapshot_id),
                1001,
                0,
                &["inventory"],
            );
            request_run(store, &foreign_run)
                .await
                .expect("queue foreign run");
            let mut another_target = input.clone();
            another_target.target = "validation".into();
            publish_snapshot(store, &another_target)
                .await
                .expect("publish second target");
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            evaluate_trigger(store, &lease, trigger_id)
                .await
                .expect("evaluate due schedule");
            let mut manual_ids = Vec::new();
            for (id, node) in [(100, "customers"), (101, "products")] {
                let run = request((location_id, published.snapshot_id), id, 0, &[node]);
                manual_ids.push(run.run_id);
                request_run(store, &run).await.expect("queue manual run");
            }
            let change = TriggerChangeRequest {
                event_id: Uuid::now_v7(),
                trigger_id,
                actor: "test-admin".into(),
                reason: "Pause orders refresh".into(),
                change: TriggerChange::Pause,
            };
            let audit = AuditContext {
                actor: "test-admin".into(),
                granting_role: "admin".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            change_trigger(store, &audit, &change)
                .await
                .expect("pause trigger");
            let expiry = Utc::now() + chrono::Duration::hours(1);
            let token = issue_token(
                store,
                &audit,
                CredentialScope::Location { location_id },
                expiry,
            )
            .await
            .expect("location token");
            let claim = claim_next_run::<SqlRunHost>(
                store,
                &lease,
                &BTreeMap::new(),
                Some((location_id, "development")),
            )
            .await
            .expect("claim")
            .expect("work");
            with_database_clock(Utc::now(), async {
            let worker = issue_token(
                store,
                &audit,
                CredentialScope::Run {
                    run_id: claim.request.run_id,
                    claim_id: claim.claim_id,
                },
                expiry,
            )
            .await
            .expect("worker token");
            let api = start_api(store).await;
            let client = client_builder()
                .timeout(Duration::from_secs(5))
                .build()
                .expect("HTTP client");
            let prefix = format!(
                "{}/api/locations/{location_id}/targets/development",
                api.url
            );
            let run_path = format!("{prefix}/runs");
            let node_path = format!("{prefix}/runs/{}/nodes", manual_ids[0]);
            let trigger_path = format!("{prefix}/triggers");
            let event_path = format!("{trigger_path}/{trigger_id}/events");
            let tick_path = format!("{trigger_path}/{trigger_id}/ticks");
            let invocation_path = format!("{prefix}/runs/{}/invocations", claim.request.run_id);
            let recall_path = format!(
                "{prefix}/runs/{}/recall/events?invocation=worker/{}/execution",
                claim.request.run_id, claim.claim_id
            );
            let paths = [
                &run_path,
                &node_path,
                &trigger_path,
                &event_path,
                &tick_path,
                &invocation_path,
                &recall_path,
            ];
            let connection = connect_worker(
                &api.url,
                &worker.bearer,
                (claim.request.run_id, claim.claim_id),
            )
            .expect("worker HTTP connection");
            recall_contract(store, &connection, claim.claim_id).await;
            let output = chunk(0, OutputStream::Stdout, b"orders worker output");
            connection
                .publish_output(std::slice::from_ref(&output))
                .await
                .expect("output-only namespace");
            let neighboring = RowEnvelope {
                invocation_id: format!("worker/{}-other", claim.claim_id),
                invocation_started_at: "2026-01-02T03:04:05Z".into(),
                producer_version: "test".into(),
            };
            publish_recall(store, &[output_row(&neighboring, &output)])
                .await
                .expect("neighboring namespace");
            let invocations = read_json(&client, (&invocation_path, &token.bearer)).await;
            let invocation_ids = invocations
                .as_array()
                .expect("run invocations")
                .iter()
                .map(|row| {
                    row["invocation_id"]
                        .as_str()
                        .expect("invocation ID")
                        .to_owned()
                })
                .collect::<Vec<_>>();
            assert_eq!(
                invocation_ids,
                vec![
                    format!("scheduler/{}", claim.request.run_id),
                    format!("worker/{}", claim.claim_id),
                    format!("worker/{}/another-invocation", claim.claim_id),
                    format!("worker/{}/backlog", claim.claim_id),
                    format!("worker/{}/execution", claim.claim_id),
                    format!("worker/{}/native-writer", claim.claim_id),
                ]
            );
            let evidence = read_json(&client, (&recall_path, &token.bearer)).await;
            assert_eq!(evidence.as_array().expect("worker events").len(), 1);
            assert_eq!(evidence[0]["duration_ms"], json!(12.75));
            assert_eq!(evidence[0]["row_count"], json!(9));
            assert_eq!(
                read_json(&client, (&format!("{recall_path}&limit=0"), &token.bearer)).await,
                json!([])
            );
            for path in [
                recall_path.replace(
                    &format!("worker/{}/execution", claim.claim_id),
                    &format!("scheduler/{}", foreign_run.run_id),
                ),
                recall_path.replace(
                    &format!("worker/{}/execution", claim.claim_id),
                    &format!("worker/{}-other/execution", claim.claim_id),
                ),
                recall_path.replace(
                    &format!("/runs/{}/", claim.request.run_id),
                    &format!("/runs/{}/", manual_ids[0]),
                ),
                recall_path.replace(
                    &format!("/runs/{}/", claim.request.run_id),
                    &format!("/runs/{}/", foreign_run.run_id),
                ),
                recall_path.replace("/development/", "/validation/"),
            ] {
                assert_eq!(
                    client
                        .get(path)
                        .bearer_auth(&token.bearer).header(crate::releases::constants::VERSION_HEADER, crate::releases::constants::TEST_RELEASE)
                        .send()
                        .await
                        .expect("Recall scope denial")
                        .status(),
                    StatusCode::NOT_FOUND
                );
            }
            assert_eq!(
                client
                    .get(recall_path.replace("/recall/events?", "/recall/unknown?"))
                    .bearer_auth(&token.bearer).header(crate::releases::constants::VERSION_HEADER, crate::releases::constants::TEST_RELEASE)
                    .send()
                    .await
                    .expect("unknown view")
                    .status(),
                StatusCode::BAD_REQUEST
            );
            let scheduler_path = format!(
                "{prefix}/runs/{}/recall/events?invocation=scheduler/{}",
                claim.request.run_id, claim.request.run_id
            );
            let history = read_json(&client, (&scheduler_path, &token.bearer)).await;
            assert!(
                history
                    .as_array()
                    .expect("run history")
                    .iter()
                    .any(|row| row["event_type"] == "run_claimed")
            );
            let runs = read_json(&client, (&run_path, &token.bearer)).await;
            assert_eq!(
                runs["runs"].as_array().expect("runs").len(),
                test_case.expected_runs,
                "{}",
                test_case.description
            );
            assert!(
                runs["runs"]
                    .as_array()
                    .expect("runs")
                    .iter()
                    .all(|run| run["location_id"] == location_id.to_string()
                        && run["target"] == "development")
            );
            let nodes = read_json(&client, (&node_path, &token.bearer)).await;
            assert_eq!(nodes.as_array().expect("nodes").len(), 1);
            assert_eq!(nodes[0]["node_key"], "customers");
            assert_eq!(nodes[0]["status"], "pending");
            let triggers = read_json(&client, (&trigger_path, &token.bearer)).await;
            assert_eq!(triggers.as_array().expect("triggers").len(), 1);
            assert_eq!(triggers[0]["trigger_id"], trigger_id.to_string());
            assert_eq!(triggers[0]["status"], "paused");
            let events = read_json(&client, (&event_path, &token.bearer)).await;
            assert_eq!(events.as_array().expect("events").len(), 1);
            assert_eq!(events[0]["request_json"], json!(change));
            let (transaction, _) = query(
                begin(store, TransactionMode::Write).await.expect("seed older tick"),
                "INSERT INTO sqb_ticks (tick_id,trigger_id,scheduled_for,evaluated_at,epoch,outcome) \
                 VALUES ($1,$2,$3,$3,1,'covered')",
                vec![
                    Parameter::Id(Uuid::now_v7()),
                    Parameter::Id(trigger_id),
                    Parameter::Time(calendar_time(1)),
                ],
            )
            .await
            .expect("older tick");
            commit(transaction).await.expect("commit older tick");
            let ticks = read_json(&client, (&tick_path, &token.bearer)).await;
            assert_eq!(
                ticks.as_array().expect("ticks").len(),
                test_case.expected_ticks
            );
            assert_eq!(ticks[0]["outcome"], "requested");
            assert_eq!(ticks[0]["scheduled_for"], calendar_text(2));
            assert_eq!(ticks[1]["outcome"], "covered");
            let administrator = bootstrap_user(store, &audit, "orders-admin")
                .await
                .expect("administrator");
            for (target, expected) in [
                ("development", ticks[0].clone()),
                ("validation", json!(null)),
            ] {
                let listed = list_person_triggers::<Action, SqlRunHost>(
                    store,
                    (&audit, administrator),
                    (location_id, target),
                    DefaultRole::None,
                )
                .await
                .expect("person triggers");
                assert_eq!(listed.len(), 1, "{target}");
                assert_eq!(
                    json!(listed[0].latest_tick),
                    expected,
                    "newest tick only, never another target's"
                );
            }
            let mut extra = input.clone();
            extra.generation += 1;
            extra.nodes.remove("products");
            extra.git_dirty = !input.git_dirty;
            extra.documents.insert(
                "roles".into(),
                json!({"order_support": {"description": "Answer order questions", "grants": [{"nodes": ["tag:orders"],
                    "permissions": ["view"], "resolved_nodes": {"tag:orders": ["orders"]}}]}}),
            );
            let connection = json!({"adapter": "postgres", "account": null, "host": "db.example.com",
                "user": "orders", "role": null, "warehouse": null, "database": "orders",
                "auth_method": "password", "warehouses": [], "names": {}});
            extra
                .documents
                .insert("connection".into(), connection.clone());
            publish_snapshot(store, &extra)
                .await
                .expect("second publication");
            input.generation = extra.generation;
            let history = list_person_snapshots::<Action, SqlRunHost>(
                store,
                (&audit, administrator),
                ((location_id, "development"), 20),
                DefaultRole::None,
            )
            .await
            .expect("person snapshots");
            assert_eq!(
                history.iter().map(|s| s.generation).collect::<Vec<_>>(),
                [extra.generation, published.generation],
                "newest first, this target only"
            );
            assert_eq!(
                json!(history[0].changes),
                json!([{"change_kind": "removed", "subject_key": "products", "compiled_only": false, "detail": null, "columns": []},
                    {"change_kind": "added", "subject_key": "role:order_support", "compiled_only": false, "detail": null, "columns": []}]),
                "only the subjects that changed; a role assigner sees the role's name"
            );
            assert_eq!(
                [json!(history[0].connection), json!(history[1].connection)],
                [connection.clone(), json!(null)],
                "each publication carries the connection settings it was published with"
            );
            let viewer = create_principal(store, &audit, "orders-viewer")
                .await
                .expect("viewer");
            assign_builtin_role::<Action>(
                store,
                (&audit, administrator),
                &RoleAssignmentRequest {
                    principal_id: viewer,
                    role: BuiltinRole::Viewer.into(),
                    location_id: Some(location_id),
                    target: Some("development".into()),
                    revoke: false,
                },
            )
            .await
            .expect("viewer role");
            assert_eq!(
                json!(
                    list_person_snapshots::<Action, SqlRunHost>(
                        store,
                        (&audit, viewer),
                        ((location_id, "development"), 1),
                        DefaultRole::None,
                    )
                    .await
                    .expect("viewer snapshots")[0]
                        .changes
                ),
                json!([{"change_kind": "removed", "subject_key": "products", "compiled_only": false, "detail": null, "columns": []},
                    {"change_kind": "added", "subject_key": "role:", "compiled_only": false, "detail": null, "columns": []}]),
                "a viewer sees that a role changed, not which"
            );
            assert_eq!(
                json!(
                    list_person_snapshots::<Action, SqlRunHost>(
                        store,
                        (&audit, viewer),
                        ((location_id, "development"), 1),
                        DefaultRole::None,
                    )
                    .await
                    .expect("viewer snapshots")[0]
                        .connection
                ),
                connection,
                "everyone who can view the location sees its connection settings"
            );
            let run = (location_id, "development", claim.request.run_id);
            let execution = format!("worker/{}/execution", claim.claim_id);
            let run_events = read_person_run_events::<Action, SqlRunHost>(
                store,
                (&audit, viewer),
                (run, (0, 1000, &[])),
                DefaultRole::None,
            )
            .await
            .expect("viewer events")
            .expect("claimed run");
            assert!(
                run_events
                    .iter()
                    .any(|event| event.event_type == "run_claimed"),
                "scheduler invocation"
            );
            assert!(
                run_events
                    .iter()
                    .any(|event| event.invocation_id == execution
                        && event.duration_ms == Some(12.75)),
                "nested worker invocation"
            );
            assert!(
                run_events
                    .iter()
                    .all(|event| !event.invocation_id.contains("-other")),
                "a neighboring claim prefix is not this run"
            );
            assert!(
                run_events
                    .windows(2)
                    .all(|pair| pair[0].storage_id < pair[1].storage_id)
            );
            let page = read_person_run_events::<Action, SqlRunHost>(
                store,
                (&audit, viewer),
                (run, (run_events[0].storage_id, 1, &[])),
                DefaultRole::None,
            )
            .await
            .expect("event page")
            .expect("claimed run");
            assert_eq!(
                page.iter()
                    .map(|event| event.storage_id)
                    .collect::<Vec<_>>(),
                [run_events[1].storage_id],
                "the cursor resumes after the last event"
            );
            let wanted = ["run_claimed".to_owned(), "invocation_started".to_owned()];
            let typed = read_person_run_events::<Action, SqlRunHost>(
                store,
                (&audit, viewer),
                (run, (0, 1000, &wanted)),
                DefaultRole::None,
            )
            .await
            .expect("typed events")
            .expect("claimed run");
            assert_eq!(
                typed
                    .iter()
                    .map(|event| event.storage_id)
                    .collect::<Vec<_>>(),
                run_events
                    .iter()
                    .filter(|event| wanted.contains(&event.event_type))
                    .map(|event| event.storage_id)
                    .collect::<Vec<_>>(),
                "a types filter returns exactly the run's events of those types"
            );
            assert!(
                typed.len() < run_events.len(),
                "the filter leaves other types out"
            );
            let mut statements: Vec<(String, Option<f64>)> = read_person_run_statements(
                store,
                (&audit, viewer),
                (run, (0, 100)),
                DefaultRole::None,
            )
            .await
            .expect("viewer statements")
            .expect("claimed run")
            .iter()
            .map(|statement| (statement.invocation_id.clone(), statement.duration_ms))
            .collect();
            statements.sort_by(|left, right| left.0.cmp(&right.0));
            assert_eq!(
                statements,
                [
                    (
                        format!("worker/{}/another-invocation", claim.claim_id),
                        Some(13.25)
                    ),
                    (execution.clone(), Some(12.75)),
                ]
            );
            let statement_id = read_person_run_statements(
                store,
                (&audit, administrator),
                (run, (0, 100)),
                DefaultRole::None,
            )
            .await
            .expect("statements")
            .expect("claimed run")
            .iter()
            .find(|statement| statement.invocation_id == execution)
            .expect("execution statement")
            .statement_id
            .clone();
            for refused in [
                read_person_run_statement_sql(
                    store,
                    (&audit, viewer),
                    (run, &statement_id),
                    DefaultRole::None,
                )
                .await
                .map(|_| ()),
                read_person_run_output::<Action, SqlRunHost>(store, (&audit, viewer), (run, Action::ViewEvidence), DefaultRole::None)
                    .await
                    .map(|_| ()),
            ] {
                assert!(
                    matches!(refused, Err(ControlError::Denied { .. })),
                    "SQL and output need view.sql and view.evidence, which a viewer lacks"
                );
            }
            let sql = read_person_run_statement_sql(
                store,
                (&audit, administrator),
                (run, &statement_id),
                DefaultRole::None,
            )
            .await
            .expect("statement SQL")
            .expect("the run's own statement");
            assert_eq!(
                (sql.statement_id.as_str(), sql.sql),
                (statement_id.as_str(), None)
            );
            let output =
                read_person_run_output::<Action, SqlRunHost>(store, (&audit, administrator), (run, Action::ViewEvidence), DefaultRole::None)
                    .await
                    .expect("run output")
                    .expect("claimed run");
            let own = format!("worker/{}", claim.claim_id);
            assert!(
                output.lines.iter().all(|line| line.invocation_id == own
                    || line.invocation_id.starts_with(&format!("{own}/"))),
                "only this run's worker invocations"
            );
            assert_eq!(
                output
                    .lines
                    .iter()
                    .filter(|line| (line.stream.as_str(), line.text.as_str())
                        == ("stdout", "orders worker output"))
                    .count(),
                1,
                "the neighboring claim prefix's identical line is left out"
            );
            let elsewhere = (location_id, "development", foreign_run.run_id);
            assert!(
                read_person_run_events::<Action, SqlRunHost>(
                    store,
                    (&audit, administrator),
                    (elsewhere, (0, 10, &[])),
                    DefaultRole::None
                )
                .await
                .expect("foreign run")
                .is_none()
                    && read_person_run_output::<Action, SqlRunHost>(
                        store,
                        (&audit, administrator),
                        (elsewhere, Action::ViewEvidence),
                        DefaultRole::None
                    )
                    .await
                    .expect("foreign run output")
                    .is_none()
                    && read_person_run_statement_sql(
                        store,
                        (&audit, administrator),
                        ((location_id, "development", manual_ids[0]), &statement_id),
                        DefaultRole::None,
                    )
                    .await
                    .expect("another run's statement")
                    .is_none(),
                "another location's run and another run's statement are not found"
            );
            assert!(!history[1].changes.is_empty());
            assert_eq!(
                (history[0].git_dirty, history[1].git_dirty),
                (extra.git_dirty, input.git_dirty),
                "the working-tree flag survives each store's boolean type"
            );
            assert_eq!(
                list_person_snapshots::<Action, SqlRunHost>(
                    store,
                    (&audit, administrator),
                    ((location_id, "development"), 1),
                    DefaultRole::None,
                )
                .await
                .expect("bounded snapshots")
                .len(),
                1
            );
            for path in [&run_path, &event_path, &tick_path, &invocation_path] {
                let bounded = read_json(&client, (&format!("{path}?limit=1"), &token.bearer)).await;
                assert_eq!(
                    bounded
                        .get("runs")
                        .unwrap_or(&bounded)
                        .as_array()
                        .expect("bounded history")
                        .len(),
                    1
                );
                let empty = read_json(&client, (&format!("{path}?limit=0"), &token.bearer)).await;
                assert_eq!(empty.get("runs").unwrap_or(&empty), &json!([]));
                assert_eq!(
                    client
                        .get(format!("{path}?limit=invalid"))
                        .bearer_auth(&token.bearer).header(crate::releases::constants::VERSION_HEADER, crate::releases::constants::TEST_RELEASE)
                        .send()
                        .await
                        .expect("invalid limit")
                        .status(),
                    StatusCode::BAD_REQUEST
                );
            }
            for path in paths {
                assert_eq!(
                    client
                        .get(path)
                        .send()
                        .await
                        .expect("unauthenticated read")
                        .status(),
                    StatusCode::UNAUTHORIZED
                );
                assert_eq!(
                    client
                        .get(path)
                        .bearer_auth(&worker.bearer).header(crate::releases::constants::VERSION_HEADER, crate::releases::constants::TEST_RELEASE)
                        .send()
                        .await
                        .expect("wrong credential scope")
                        .status(),
                    StatusCode::FORBIDDEN
                );
                assert_eq!(
                    client
                        .get(path.replace(&location_id.to_string(), &other.to_string()))
                        .bearer_auth(&token.bearer).header(crate::releases::constants::VERSION_HEADER, crate::releases::constants::TEST_RELEASE)
                        .send()
                        .await
                        .expect("cross-location read")
                        .status(),
                    StatusCode::FORBIDDEN
                );
            }
            for path in [
                node_path.replace(&manual_ids[0].to_string(), &foreign_run.run_id.to_string()),
                event_path.replace(&trigger_id.to_string(), &foreign_trigger.to_string()),
                tick_path.replace(&trigger_id.to_string(), &foreign_trigger.to_string()),
                invocation_path.replace(
                    &claim.request.run_id.to_string(),
                    &foreign_run.run_id.to_string(),
                ),
                node_path.replace("/development/", "/validation/"),
                event_path.replace("/development/", "/validation/"),
                tick_path.replace("/development/", "/validation/"),
                invocation_path.replace("/development/", "/validation/"),
            ] {
                assert_eq!(
                    client
                        .get(path)
                        .bearer_auth(&token.bearer).header(crate::releases::constants::VERSION_HEADER, crate::releases::constants::TEST_RELEASE)
                        .send()
                        .await
                        .expect("nested ID cannot bypass scope")
                        .status(),
                    StatusCode::NOT_FOUND
                );
            }
            assert_eq!(
                read_json(
                    &client,
                    (
                        &run_path.replace("/development/", "/validation/"),
                        &token.bearer
                    )
                )
                .await,
                json!({"runs": [], "unreadable": []})
            );
            let validation = read_json(
                &client,
                (
                    &trigger_path.replace("/development/", "/validation/"),
                    &token.bearer,
                ),
            )
            .await;
            assert_eq!(validation.as_array().expect("other target").len(), 1);
            assert_ne!(validation[0]["trigger_id"], trigger_id.to_string());
            let openapi: serde_json::Value = client
                .get(format!("{}/api/openapi.json", api.url))
                .send()
                .await
                .expect("OpenAPI")
                .json()
                .await
                .expect("OpenAPI JSON");
            for path in [
                "/api/locations/{location_id}/targets/{target}/runs",
                "/api/locations/{location_id}/targets/{target}/runs/{run_id}/nodes",
                "/api/locations/{location_id}/targets/{target}/runs/{run_id}/invocations",
                "/api/locations/{location_id}/targets/{target}/runs/{run_id}/recall/{view}",
                "/api/locations/{location_id}/targets/{target}/triggers",
                "/api/locations/{location_id}/targets/{target}/triggers/{trigger_id}/events",
                "/api/locations/{location_id}/targets/{target}/triggers/{trigger_id}/ticks",
            ] {
                assert_eq!(
                    openapi["paths"][path]["get"]["security"],
                    json!([{"bearer": []}])
                );
            }
            input.generation += 1;
            input.documents.insert("triggers".into(), json!({}));
            publish_snapshot(store, &input)
                .await
                .expect("remove declaration");
            assert_eq!(
                read_json(&client, (&trigger_path, &token.bearer)).await,
                json!([])
            );
            assert_eq!(
                read_json(&client, (&event_path, &token.bearer)).await,
                events
            );
            assert_eq!(read_json(&client, (&tick_path, &token.bearer)).await, ticks);
            change_run::<SqlRunHost>(
                store,
                RunAuthority::Scheduler(&lease),
                &RunChangeRequest {
                    event_id: Uuid::now_v7(),
                    run_id: claim.request.run_id,
                    claim_id: Some(claim.claim_id),
                    change: RunChange::Finished {
                        outcome: RunOutcome::Failed,
                        reason: "Stop scoped read fixture".into(),
                        reason_code: Some(RunReasonCode::WorkerLost),
                        exit_code: Some(1),
                        help: None,
                    },
                },
            )
            .await
            .expect("terminalize worker and release liveness");
            assert_eq!(
                read_json(&client, (&invocation_path, &token.bearer)).await,
                invocations,
                "invocation discovery uses retained facts, not active liveness"
            );
            assert_eq!(
                read_json(&client, (&recall_path, &token.bearer)).await,
                evidence,
                "historical Recall remains authorized after the active claim is removed"
            );
            revoke_token(store, &audit, token.identity.token_id)
                .await
                .expect("revoke location");
            for path in paths {
                assert_eq!(
                    client
                        .get(path)
                        .bearer_auth(&token.bearer).header(crate::releases::constants::VERSION_HEADER, crate::releases::constants::TEST_RELEASE)
                        .send()
                        .await
                        .expect("revoked read")
                        .status(),
                    StatusCode::UNAUTHORIZED
                );
            }
            stop_api(api).await;
            })
            .await;
            close_test_store(fixture).await;
        });
    }
}
