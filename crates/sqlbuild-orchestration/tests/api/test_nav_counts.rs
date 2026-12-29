//! The sidebar's counts read through the public API: each number is what the person's listings would count.

use reqwest::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::api::tests::helpers::stop_api;
use crate::api::tests::test_types::NavCountsTestCase;
use crate::api::tests::warehouse_history_helpers::{
    PASSWORD, batch, fixture, get, login, seed_target, start_password_api,
};
use crate::authorization::models::Action;
use crate::authorization::tests::role_helpers::{SUPPORT_ROLE, orders_grant};
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::declarations::main::triggers::change_trigger::change_trigger;
use crate::declarations::models::TriggerRecord;
use crate::runs::main::requests::request_job_run::request_job_run;
use crate::runs::models::JobRunRequest;
use crate::runs::tests::helpers::snapshot;
use crate::scheduler::tests::contracts::ticks::helpers::calendar_text;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::warehouse_metadata::main::ingest::ingest_audit_results::ingest_audit_results;
use dagnet_auth::access::main::administrators::assign_builtin_role::assign_builtin_role;
use dagnet_auth::access::models::{RoleAssignmentRequest, RoleKey};
use dagnet_auth::credentials::main::identities::create_principal::create_principal;
use dagnet_auth::credentials::main::sessions::login_password::login_password;
use dagnet_auth::credentials::main::sessions::set_password::set_password;
use dagnet_auth::credentials::models::{AuditContext, PasswordAuthority, PasswordLogin};
use dagnet_server::declarations::main::list_triggers::list_triggers;
use dagnet_server::scheduler::models::{TriggerChange, TriggerChangeRequest};
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{Parameter, TransactionMode};

/// Active runs and triggers the listings count, by name.
const JOBS: [&str; 3] = ["orders", "customers", "products"];

#[test]
fn given_failing_checks_active_runs_and_a_paused_trigger_when_a_viewer_reads_the_counts_then_each_matches_its_listing()
 {
    let test_cases = [
        NavCountsTestCase {
            description: "SQLite counts",
            backend: Backend::Sqlite,
            expected_counts: json!({"catalog_nodes": 4, "failing_checks": 2, "active_runs": 1, "paused_triggers": 1}),
        },
        NavCountsTestCase {
            description: "PostgreSQL counts",
            backend: Backend::Postgres,
            expected_counts: json!({"catalog_nodes": 4, "failing_checks": 2, "active_runs": 1, "paused_triggers": 1}),
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture_store) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture_store.store;
            let (location, session_id) = seed_target(store).await;
            // By newest result, one check passed after failing, one errored and one warned; the errored one is also ignored by its build.
            let data = fixture("check_identity.json");
            let base = fixture("audit_result_history.json")["record"].clone();
            let mut records: Vec<Value> = data["results"]
                .as_array()
                .expect("results")
                .iter()
                .map(|result| {
                    let check = &data["checks"][result["check"].as_u64().expect("check") as usize];
                    let mut record = base.clone();
                    for (key, value) in check.as_object().expect("check").iter().chain(
                        result
                            .as_object()
                            .expect("result")
                            .iter()
                            .filter(|(key, _)| *key != "check"),
                    ) {
                        record[key] = value.clone();
                    }
                    record["audit_name"] = data["audit_name"].clone();
                    record
                })
                .collect();
            for record in records
                .iter_mut()
                .filter(|record| record["result_id"] == "archived-orders-not-null-1")
            {
                record["outcome"] = json!("warn");
            }
            ingest_audit_results(
                store,
                (location, "development"),
                &batch(session_id, "audit_results", records),
            )
            .await
            .expect("real audit ingestion");
            let mut published = snapshot(location);
            published.generation = 2;
            published.documents.insert(
                "jobs".into(),
                json!(
                    JOBS.iter()
                        .map(|job| (
                            job.to_string(),
                            json!({"description": format!("Build {job}"), "selection": [job]})
                        ))
                        .collect::<serde_json::Map<_, _>>()
                ),
            );
            let schedule = |job: &str| {
                json!({"description": format!("Refresh {job}"), "job_key": job, "starts_at": calendar_text(0),
                "schedule": {"kind": "calendar", "times": [calendar_text(0), "2030-01-01T00:00:00Z"], "refresh_at": "2029-01-01T00:00:00Z"}})
            };
            published.documents.insert(
                "triggers".into(),
                json!({"daily_orders": schedule("orders"), "daily_customers": schedule("customers")}),
            );
            // The support role may view the orders node only, so every listing of the whole target refuses it.
            published.documents.insert(
                "roles".into(),
                json!({SUPPORT_ROLE: {"description": "Answer order questions", "grants": [orders_grant(json!(["view"]), &["orders"])]}}),
            );
            publish_snapshot(store, &published)
                .await
                .expect("jobs, triggers and roles");
            let context = AuditContext {
                actor: "orders-admin".into(),
                granting_role: "orders-admin".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            let PasswordLogin::Authenticated(admin) = login_password(
                store,
                &AuditContext {
                    ip_address: Some("127.0.0.1".parse().expect("local peer")),
                    ..context.clone()
                },
                ("orders-admin", PASSWORD),
            )
            .await
            .expect("admin login") else {
                panic!("authenticated administrator");
            };
            let support = create_principal(store, &context, "support-person")
                .await
                .expect("person");
            set_password(
                store,
                &context,
                PasswordAuthority::Operator(support),
                PASSWORD,
            )
            .await
            .expect("password");
            assert!(
                assign_builtin_role::<Action>(
                    store,
                    (&context, admin.identity.principal_id),
                    &RoleAssignmentRequest {
                        principal_id: support,
                        role: RoleKey::Custom(SUPPORT_ROLE.into()),
                        location_id: Some(location),
                        target: Some("development".into()),
                        revoke: false,
                    },
                )
                .await
                .expect("support role")
            );
            let paused = list_triggers::<TriggerRecord>(store, location, "development")
                .await
                .expect("triggers")
                .into_iter()
                .find(|trigger| trigger.name == "daily_orders")
                .expect("daily orders");
            assert!(
                change_trigger(
                    store,
                    &context,
                    &TriggerChangeRequest {
                        event_id: Uuid::now_v7(),
                        trigger_id: paused.trigger_id,
                        actor: "orders-admin".into(),
                        reason: "maintenance".into(),
                        change: TriggerChange::Pause,
                    }
                )
                .await
                .expect("pause")
            );
            let mut runs = Vec::new();
            for job in JOBS {
                let request = job_request(location, job);
                assert!(
                    request_job_run(store, (&context, None), &request)
                        .await
                        .expect("queued run")
                );
                runs.push(request.run_id);
            }
            let elsewhere = job_request(location, "orders");
            assert!(
                request_job_run(store, (&context, None), &elsewhere)
                    .await
                    .expect("queued run")
            );
            // The customers run has finished, the products run belongs to the orders run and the last orders run is
            // another target's; none counts as active.
            let transaction = begin(store, TransactionMode::Write).await.expect("begin");
            let (transaction, _) = query(
                transaction,
                "UPDATE sqb_runs SET status='success', ended_at=$2 WHERE run_id=$1",
                vec![Parameter::Id(runs[1]), Parameter::Time(chrono::Utc::now())],
            )
            .await
            .expect("finished run");
            let (transaction, _) = query(
                transaction,
                "UPDATE sqb_runs SET parent_run_id=$1 WHERE run_id=$2",
                vec![Parameter::Id(runs[0]), Parameter::Id(runs[2])],
            )
            .await
            .expect("member run");
            let (transaction, _) = query(
                transaction,
                "UPDATE sqb_runs SET target='production' WHERE run_id=$1",
                vec![Parameter::Id(elsewhere.run_id)],
            )
            .await
            .expect("another target's run");
            commit(transaction).await.expect("commit");

            let (api, client) = start_password_api(store).await;
            let viewer = login(&client, &api.url, "orders-viewer").await;
            let read = |path: &str| {
                format!("/api/control/locations/{location}/targets/development/{path}")
            };
            let (status, counts) = get(&client, (&api.url, &viewer), &read("nav-counts")).await;
            assert_eq!(status, StatusCode::OK, "{}", test_case.description);
            assert_eq!(
                counts, test_case.expected_counts,
                "{}",
                test_case.description
            );
            // The same numbers, counted from each listing the way the sidebar counted them before.
            let listed = |value: Value| value.as_array().expect("listing").clone();
            let nodes = listed(get(&client, (&api.url, &viewer), &read("nodes")).await.1);
            let checks = listed(get(&client, (&api.url, &viewer), &read("checks")).await.1);
            let listed_runs =
                listed(get(&client, (&api.url, &viewer), &read("runs")).await.1["runs"].clone());
            let triggers = listed(get(&client, (&api.url, &viewer), &read("triggers")).await.1);
            let failing = |check: &&Value| {
                ["fail", "error", "warn"].contains(&check["outcome"].as_str().unwrap_or_default())
            };
            let active = |run: &&Value| {
                run["parent_run_id"].is_null()
                    && ["queued", "launched", "running", "unresponsive"]
                        .contains(&run["status"].as_str().unwrap_or_default())
            };
            assert_eq!(
                counts,
                json!({
                    "catalog_nodes": nodes.len(),
                    "failing_checks": checks.iter().filter(failing).count(),
                    "active_runs": listed_runs.iter().filter(active).count(),
                    "paused_triggers": triggers.iter().filter(|trigger| trigger["status"] == "paused").count(),
                }),
                "{}: each count is its listing's",
                test_case.description
            );
            // A thousand newer runs that have finished push the active orders run out of the newest 1,000 the sidebar
            // used to count from; the server still counts it.
            for _ in 0..1_000 {
                let request = job_request(location, "customers");
                assert!(
                    request_job_run(store, (&context, None), &request)
                        .await
                        .expect("queued run")
                );
            }
            let transaction = begin(store, TransactionMode::Write).await.expect("begin");
            let (transaction, _) = query(
                transaction,
                "UPDATE sqb_runs SET status='success', ended_at=$1 WHERE run_id<>$2 AND status='queued'",
                vec![Parameter::Time(chrono::Utc::now()), Parameter::Id(runs[0])],
            )
            .await
            .expect("finished runs");
            commit(transaction).await.expect("commit");
            let newest = listed(
                get(&client, (&api.url, &viewer), &read("runs?limit=1000"))
                    .await
                    .1["runs"]
                    .clone(),
            );
            assert_eq!(newest.len(), 1_000, "{}", test_case.description);
            assert_eq!(
                newest.iter().filter(active).count(),
                0,
                "{}: the newest 1,000 hold no active run",
                test_case.description
            );
            let (_, counts) = get(&client, (&api.url, &viewer), &read("nav-counts")).await;
            assert_eq!(
                counts["active_runs"], 1,
                "{}: an active run older than the newest 1,000",
                test_case.description
            );
            // A person who may list only part of the target is refused the counts as each listing refuses them.
            let support = login(&client, &api.url, "support-person").await;
            let audited = || async {
                let transaction = begin(store, TransactionMode::Read)
                    .await
                    .expect("audit cut");
                let (transaction, rows) = query(
                    transaction,
                    "SELECT COUNT(*) AS rows FROM sqb_security_audit",
                    vec![],
                )
                .await
                .expect("audit");
                commit(transaction).await.expect("close audit cut");
                rows[0]["rows"].as_i64().expect("count")
            };
            let before = audited().await;
            assert_eq!(
                get(&client, (&api.url, &support), &read("nav-counts"))
                    .await
                    .0,
                StatusCode::FORBIDDEN
            );
            assert_eq!(
                audited().await - before,
                1,
                "{}: one refusal, audited once",
                test_case.description
            );
            for path in ["nav-counts", "nodes", "checks", "runs", "triggers"] {
                let (status, _) = get(&client, (&api.url, &support), &read(path)).await;
                assert_eq!(
                    status,
                    StatusCode::FORBIDDEN,
                    "{}: {path}",
                    test_case.description
                );
            }
            stop_api(api).await;
            close_test_store(fixture_store).await;
        });
    }
}

/// A manual run of `job` on the development target.
fn job_request(location: Uuid, job: &str) -> JobRunRequest {
    JobRunRequest {
        run_id: Uuid::now_v7(),
        location_id: location,
        target: "development".into(),
        job_key: job.into(),
        reason: format!("Refresh {job}"),
        priority: 0,
        window: None,
        full_refresh: false,
        select: Vec::new(),
        exclude: Vec::new(),
    }
}
