//! Existing human authentication mechanisms share live authority, never machine authority.

use crate::authorization::models::Action;
use crate::declarations::models::TriggerRecord;
use crate::sensors::models::SensorDefinition;
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::api::tests::helpers::{check_in, stop_api};
use crate::api::tests::oidc_helpers::{start_provider, stop_provider};
use crate::api::tests::person_sessions_helpers::{
    browser_sessions, forged_request, queue_counts, request,
};
use crate::api::tests::person_sessions_test_types::SessionRoleCase;
use crate::api::tests::test_types::LocationWorkTestCase;
use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::replica_helpers::second_store;
use crate::control_store::tests::store_helpers::{
    close_store, close_test_store, open_test_store, run,
};
use crate::control_store::tests::store_test_types::Backend;
use crate::platform::models::LocationWork;
use crate::runs::tests::helpers::{request as run_request, request_run};
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::sensors::tests::helpers::snapshot;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::snapshots::models::SnapshotNode;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_auth::access::main::administrators::assign_builtin_role::assign_builtin_role;
use dagnet_auth::access::main::people::bootstrap_user::bootstrap_user;
use dagnet_auth::access::models::RoleAssignmentRequest;
use dagnet_auth::credentials::main::identities::create_principal::create_principal;
use dagnet_auth::credentials::main::sessions::login_password::login_password;
use dagnet_auth::credentials::main::sessions::set_password::set_password;
use dagnet_auth::credentials::models::{AuditContext, PasswordAuthority, PasswordLogin};
use dagnet_server::declarations::main::list_triggers::list_triggers;
use dagnet_server::platform::main::work::read_location_work::read_location_work;
use dagnet_server::sensors::main::begin_sensor_evaluation::begin_sensor_evaluation;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::TransactionMode;

#[test]
fn given_browser_session_roles_when_work_is_requested_then_scope_revocation_and_work_kind_remain_enforced()
 {
    let test_cases = [
        LocationWorkTestCase {
            description: "SQLite browser session matrix",
            backend: Backend::Sqlite,
            expected_generation: 1,
        },
        LocationWorkTestCase {
            description: "PostgreSQL browser session matrix",
            backend: Backend::Postgres,
            expected_generation: 1,
        },
    ];
    for test_case in test_cases {
        run(async {
            let fixture = open_test_store(test_case.backend).await.expect("database");
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let replica = second_store(store).await;
            let context = AuditContext {
                actor: "control-store-owner".into(),
                granting_role: "control-store-owner".into(),
                request_id: Uuid::now_v7(),
                ip_address: Some(std::net::Ipv4Addr::LOCALHOST.into()),
            };
            let admin = bootstrap_user(store, &context, "orders-admin")
                .await
                .expect("administrator");
            let person = create_principal(store, &context, "orders-person")
                .await
                .expect("person");
            for id in [admin, person] {
                set_password(
                    store,
                    &context,
                    PasswordAuthority::Operator(id),
                    "orders-password-2026",
                )
                .await
                .expect("password");
            }
            let PasswordLogin::Authenticated(admin_session) =
                login_password(store, &context, ("orders-admin", "orders-password-2026"))
                    .await
                    .expect("admin login")
            else {
                panic!("valid admin")
            };
            let location = create_location(store, "orders", "test-owner")
                .await
                .expect("location");
            let mut input = snapshot(location);
            let semantic = json!({"metrics": [{"name": "order_count"}]});
            input.documents.insert("semantic".into(), semantic.clone());
            let sensor =
                &mut input.documents.get_mut("triggers").expect("triggers")["health_orders"];
            sensor.as_object_mut().expect("sensor").remove("when");
            sensor["function"] = json!("orders_ready");
            input.documents.get_mut("jobs").expect("jobs")["orders"]["job_concurrency_limits"] =
                json!({"warehouse_heavy": {"amount": 2, "limit": 3}});
            input.documents.insert(
                "groups".into(),
                json!({"nightly": {"description": "Nightly orders", "selection": ["orders"], "jobs": {"orders": []}}}),
            );
            let sql_input: Value = serde_json::from_str(
                &std::fs::read_to_string(
                    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                        .join("../../benchmarks/duckshop/edge_cases/orchestration/node_sql.json"),
                )
                .expect("SQL fixture"),
            )
            .expect("SQL inputs");
            let orders = input.nodes.get_mut("orders").expect("orders node");
            orders.raw_sql = Some(sql_input["raw_sql"].as_str().expect("raw SQL").into());
            orders.compiled_sql = Some(
                sql_input["compiled_sql"]
                    .as_str()
                    .expect("compiled SQL")
                    .into(),
            );
            orders.python_source = Some(
                sql_input["python_source"]
                    .as_str()
                    .expect("Python source")
                    .into(),
            );
            input.documents.insert(
                "columns".into(),
                json!({"orders": sql_input["columns_document"].clone()}),
            );
            input.nodes.insert(
                "udf:orders".into(),
                SnapshotNode {
                    kind: "udf".into(),
                    definition: json!({"name":"orders", "path":"functions/orders.sql", "arguments":[], "returns":"INTEGER"}),
                    raw_sql: None,
                    compiled_sql: Some(
                        sql_input["function_sql"]
                            .as_str()
                            .expect("function SQL")
                            .into(),
                    ),
                    python_source: None,
                },
            );
            let published = publish_snapshot(store, &input).await.expect("publication");
            check_in(store, location, "development").await;
            assert_eq!(
                published.generation, test_case.expected_generation,
                "{}",
                test_case.description
            );
            let seed_run = run_request((location, published.snapshot_id), 100, 0, &["orders"]);
            request_run(store, &seed_run)
                .await
                .expect("nonempty metadata control");
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("election")
                .expect("leader");
            let trigger = list_triggers::<TriggerRecord>(store, location, "development")
                .await
                .expect("triggers")
                .remove(0);
            let evaluation = begin_sensor_evaluation::<SensorDefinition>(
                store,
                &lease,
                (trigger.trigger_id, None),
            )
            .await
            .expect("fenced sensor request")
            .expect("requested");
            let transaction = begin(store, TransactionMode::Read)
                .await
                .expect("inspect sensor");
            let (transaction, stored) = read_location_work::<
                crate::platform::types::StoredLocationWork,
            >(transaction, evaluation.evaluation_id)
            .await
            .expect("sensor work exists");
            assert!(matches!(
                stored.expect("actual work").record.request_json.work,
                LocationWork::EvaluateSensor { .. }
            ));
            commit(transaction).await.expect("close read");
            let provider = start_provider().await;
            let sessions = browser_sessions(store, &provider, person).await;
            assert_eq!(sessions.len(), 3, "password, proxy and OIDC all execute");
            let path =
                format!("/api/control/locations/{location}/targets/development/connection-tests");
            let metadata = format!("/api/control/locations/{location}/targets/development/runs");
            let sql_path =
                format!("/api/control/locations/{location}/targets/development/nodes/orders/sql");
            let inputs: Value = serde_json::from_str(&std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../benchmarks/duckshop/edge_cases/orchestration/administrator_lifecycle.json")).expect("DuckShop matrix")).expect("JSON");
            let roles: Vec<SessionRoleCase> =
                serde_json::from_value(inputs["session_roles"].clone())
                    .expect("independent expectations");
            let mut expected_work = 1;
            let mut expected_runs = 1;
            let mut last_request = Value::Null;
            let mut listed_person_runs = 0;
            let mut launched_person_runs = 0;
            let mut prioritised_runs: Vec<Value> = Vec::new();
            let mut listed_seed_runs = 0;
            for role_case in roles {
                for role in role_case.role.iter().copied() {
                    assign_builtin_role::<Action>(
                        &replica,
                        (&context, admin_session.identity.principal_id),
                        &RoleAssignmentRequest {
                            principal_id: person,
                            role: role.into(),
                            location_id: None,
                            target: None,
                            revoke: false,
                        },
                    )
                    .await
                    .expect("assign role through independent store");
                }
                for session in &sessions {
                    let body =
                        json!({"request_id":Uuid::now_v7(), "reason":"Check orders connectivity"});
                    last_request = body.clone();
                    let connection = request(
                        &provider.client,
                        session,
                        (Method::POST, &path),
                        (&body, &session.csrf),
                    )
                    .await;
                    assert_eq!(connection.status().as_u16(), role_case.expected_connection);
                    assert_eq!(connection.headers()["cache-control"], "no-store");
                    let read = request(
                        &provider.client,
                        session,
                        (Method::GET, &format!("{path}/{}", evaluation.evaluation_id)),
                        (&Value::Null, &session.csrf),
                    )
                    .await;
                    assert_eq!(read.status().as_u16(), role_case.expected_connection);
                    let read_body: Value = read.json().await.expect("sensor response");
                    assert_eq!(
                        read_body.is_null(),
                        role_case.expected_connection == StatusCode::OK.as_u16(),
                        "authorized reads hide actual sensor work as null"
                    );
                    let page = request(
                        &provider.client,
                        session,
                        (Method::GET, &metadata),
                        (&Value::Null, &session.csrf),
                    )
                    .await;
                    assert_eq!(page.status().as_u16(), role_case.expected_metadata);
                    let page: Value = page.json().await.expect("metadata response");
                    assert_eq!(
                        (
                            page["runs"].is_array(),
                            page["unreadable"].as_array().map(Vec::len)
                        ),
                        (
                            role_case.expected_metadata == StatusCode::OK.as_u16(),
                            (role_case.expected_metadata == StatusCode::OK.as_u16()).then_some(0)
                        ),
                        "an allowed read lists the runs, every row of them readable"
                    );
                    let rows = page["runs"].as_array().into_iter().flatten();
                    let mut listed_here = 0;
                    for launched in rows
                        .clone()
                        .filter(|row| row["requested_by"] == json!(format!("principal:{person}")))
                    {
                        listed_person_runs += 1;
                        listed_here += 1;
                        for (key, expected) in [
                            ("kind", json!("job")),
                            ("origin", json!("manual")),
                            ("job_key", json!("orders")),
                            ("requester_name", json!("orders-person")),
                            ("snapshot_generation", json!(published.generation)),
                            ("git_revision", json!(input.git_revision)),
                            ("git_dirty", json!(input.git_dirty)),
                            ("sqb_version", json!(input.sqb_version)),
                            ("root_run_id", launched["run_id"].clone()),
                            ("parent_run_id", Value::Null),
                            ("trigger_name", Value::Null),
                            ("rerun_of_run_id", Value::Null),
                            (
                                "priority",
                                json!(i64::from(prioritised_runs.contains(&launched["run_id"]))),
                            ),
                            ("rewrite_history", json!(false)),
                            ("cancel_requested_at", Value::Null),
                        ] {
                            assert_eq!(launched[key], expected, "person-requested run {key}");
                        }
                    }
                    assert_eq!(
                        listed_here,
                        launched_person_runs * usize::from(page["runs"].is_array()),
                        "every earlier person launch is listed"
                    );
                    for seeded in rows.filter(|row| row["run_id"] == json!(seed_run.run_id)) {
                        listed_seed_runs += 1;
                        for (key, expected) in [
                            ("kind", json!("adhoc")),
                            ("requested_by", json!("test-operator")),
                            ("requester_name", Value::Null),
                        ] {
                            assert_eq!(seeded[key], expected, "system-requested run {key}");
                        }
                    }
                    assert!(!page.to_string().contains("select 1 as id"));
                    let known_reads = [
                        format!("{metadata}/{}/nodes", seed_run.run_id),
                        format!("/api/control/locations/{location}/targets/development/nodes"),
                        format!(
                            "/api/control/locations/{location}/targets/development/nodes/orders/runs"
                        ),
                        format!("/api/control/locations/{location}/targets/development/jobs"),
                        format!("/api/control/locations/{location}/targets/development/triggers"),
                        format!("/api/control/locations/{location}/targets/development/snapshots"),
                        format!(
                            "/api/control/locations/{location}/targets/development/ticks?since=2026-01-01T00:00:00Z"
                        ),
                        format!(
                            "/api/control/locations/{location}/targets/development/triggers/{}/ticks",
                            trigger.trigger_id
                        ),
                    ];
                    for (kind, status) in
                        [("semantic", role_case.expected_metadata), ("columns", 404)]
                    {
                        let document_path = format!(
                            "/api/control/locations/{location}/targets/development/snapshot-documents/{kind}"
                        );
                        let response = request(
                            &provider.client,
                            session,
                            (Method::GET, &document_path),
                            (&Value::Null, &session.csrf),
                        )
                        .await;
                        assert_eq!(response.status().as_u16(), status, "{document_path}");
                        assert_eq!(
                            response.json::<Value>().await.ok().as_ref() == Some(&semantic),
                            status == StatusCode::OK.as_u16(),
                            "{document_path} must return the document only on success"
                        );
                    }
                    let health_path =
                        format!("/api/control/locations/{location}/targets/development/health");
                    let health = request(
                        &provider.client,
                        session,
                        (Method::GET, &health_path),
                        (&Value::Null, &session.csrf),
                    )
                    .await;
                    assert_eq!(
                        health.status().as_u16(),
                        role_case.expected_metadata,
                        "{health_path}"
                    );
                    let health: Value = health.json().await.expect("health response");
                    assert_eq!(
                        (
                            health["state"].is_string(),
                            health["observations"].is_array()
                        ),
                        (
                            role_case.expected_metadata == StatusCode::OK.as_u16(),
                            role_case.expected_metadata == StatusCode::OK.as_u16()
                        ),
                        "{health_path}: {health}"
                    );
                    let unknown_reads = [
                        format!("{metadata}/{}/nodes", Uuid::now_v7()),
                        format!(
                            "/api/control/locations/{location}/targets/development/triggers/{}/ticks",
                            Uuid::now_v7()
                        ),
                    ];
                    for read_path in &known_reads {
                        let detail = request(
                            &provider.client,
                            session,
                            (Method::GET, read_path),
                            (&Value::Null, &session.csrf),
                        )
                        .await;
                        assert_eq!(
                            detail.status().as_u16(),
                            role_case.expected_metadata,
                            "{read_path}"
                        );
                        let detail: Value = detail.json().await.expect("detail response");
                        assert_eq!(
                            detail.is_array(),
                            role_case.expected_metadata == StatusCode::OK.as_u16(),
                            "{read_path}"
                        );
                    }
                    let granted = usize::from(role_case.expected_admin == StatusCode::OK.as_u16());
                    let mut admin_reads = Vec::new();
                    for admin_read in [
                        "/api/admin/people".to_owned(),
                        "/api/admin/roles".to_owned(),
                        format!("/api/admin/locations/{location}/targets/development/roles"),
                        "/api/admin/server".to_owned(),
                    ] {
                        let listed = request(
                            &provider.client,
                            session,
                            (Method::GET, &admin_read),
                            (&Value::Null, &session.csrf),
                        )
                        .await;
                        assert_eq!(
                            listed.status().as_u16(),
                            role_case.expected_admin,
                            "{admin_read}"
                        );
                        admin_reads.push(listed.json::<Value>().await.expect("admin read"));
                    }
                    let own: Vec<&Value> = admin_reads[0]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter(|entry| entry["principal_id"] == json!(person))
                        .collect();
                    assert_eq!(own.len(), granted, "an administrator lists the person");
                    for entry in own {
                        let mut keys: Vec<&str> = entry
                            .as_object()
                            .expect("person")
                            .keys()
                            .map(String::as_str)
                            .collect();
                        keys.sort_unstable();
                        assert_eq!(
                            keys,
                            [
                                "active_sessions",
                                "created_at",
                                "disabled_at",
                                "groups",
                                "has_password",
                                "last_signed_in_at",
                                "name",
                                "principal_id"
                            ],
                            "sign-in facts only, never secrets"
                        );
                        assert!(entry["active_sessions"].as_i64() >= Some(1));
                    }
                    assert_eq!(
                        admin_reads[1]["assignments"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter(|entry| entry["principal_id"] == json!(person)
                                && entry["role_key"] == "admin")
                            .count(),
                        granted,
                        "an administrator sees the person's admin assignment"
                    );
                    let jobs: Value = request(
                        &provider.client,
                        session,
                        (
                            Method::GET,
                            &format!("/api/control/locations/{location}/targets/development/jobs"),
                        ),
                        (&Value::Null, &session.csrf),
                    )
                    .await
                    .json()
                    .await
                    .expect("jobs response");
                    let listed_jobs: Vec<Value> =
                        jobs.as_array().into_iter().flatten().cloned().collect();
                    let expected_jobs = [
                        json!({"job_key": "nightly", "kind": "job_group", "description": "Nightly orders",
                            "selection": ["orders"], "job_concurrency_limits": [], "concurrency": null, "resolved_concurrency": null, "snapshot_id": published.snapshot_id,
                            "select": null, "declared_at": null, "owner": null, "overlap": "queue", "on_failure": null,
                            "work": {"command": "build", "clone_from": null}}),
                        json!({"job_key": "orders", "kind": "job", "description": "Refresh orders",
                            "selection": ["orders"], "job_concurrency_limits": [{"job_concurrency_limit": "warehouse_heavy", "amount": 2, "limit": 3, "cap": null, "server_limit": 3, "clamped": false, "shared_with": []}], "concurrency": null, "resolved_concurrency": null, "snapshot_id": published.snapshot_id,
                            "select": null, "declared_at": null, "owner": null, "overlap": "queue", "on_failure": null,
                            "work": {"command": "build", "clone_from": null}}),
                    ];
                    assert_eq!(
                        listed_jobs,
                        expected_jobs[..expected_jobs.len() * usize::from(jobs.is_array())],
                        "jobs list declared metadata and never settings"
                    );
                    let node_runs: Value = request(
                        &provider.client,
                        session,
                        (
                            Method::GET,
                            &format!("/api/control/locations/{location}/targets/development/nodes/orders/runs"),
                        ),
                        (&Value::Null, &session.csrf),
                    )
                    .await
                    .json()
                    .await
                    .expect("node runs response");
                    let seeded_node_runs: Vec<&Value> = node_runs
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter(|row| row["run_id"] == json!(seed_run.run_id))
                        .collect();
                    assert_eq!(
                        seeded_node_runs.len(),
                        usize::from(node_runs.is_array()),
                        "the seed run built orders once"
                    );
                    for seeded in seeded_node_runs {
                        for (key, expected) in [
                            ("job_key", Value::Null),
                            ("status", json!("pending")),
                            ("error_code", Value::Null),
                        ] {
                            assert_eq!(seeded[key], expected, "node run {key}");
                        }
                    }
                    assert_eq!(
                        node_runs
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter(|row| row["job_key"] == json!("orders"))
                            .count(),
                        launched_person_runs * usize::from(node_runs.is_array()),
                        "every person launch of the orders job built orders"
                    );
                    for read_path in &unknown_reads {
                        let missing = request(
                            &provider.client,
                            session,
                            (Method::GET, read_path),
                            (&Value::Null, &session.csrf),
                        )
                        .await;
                        assert_eq!(
                            missing.status().as_u16(),
                            if role_case.expected_metadata == StatusCode::OK.as_u16() {
                                StatusCode::NOT_FOUND.as_u16()
                            } else {
                                role_case.expected_metadata
                            },
                            "{read_path}"
                        );
                    }
                    let sql = request(
                        &provider.client,
                        session,
                        (Method::GET, &sql_path),
                        (&Value::Null, ""),
                    )
                    .await;
                    assert_eq!(sql.status().as_u16(), role_case.expected_sql);
                    assert_eq!(sql.headers()["cache-control"], "no-store");
                    let sql: Value = sql.json().await.expect("SQL response");
                    for (key, expected) in [
                        ("snapshot_id", json!(published.snapshot_id)),
                        ("node_key", json!("orders")),
                        ("raw_sql", sql_input["raw_sql"].clone()),
                        ("compiled_sql", sql_input["compiled_sql"].clone()),
                        ("python_source", sql_input["python_source"].clone()),
                    ] {
                        assert_eq!(
                            sql.get(key),
                            [None, Some(&expected)][usize::from(role_case.expected_sql == 200)]
                        );
                    }
                    assert_eq!(
                        sql.get("decision_id").is_some(),
                        role_case.expected_sql != 200
                    );
                    let unpublished = request(
                        &provider.client,
                        session,
                        (Method::GET, &sql_path.replace("development", "preview")),
                        (&Value::Null, ""),
                    )
                    .await;
                    assert_eq!(unpublished.status().as_u16(), role_case.expected_sql);
                    assert_eq!(
                        unpublished
                            .json::<Value>()
                            .await
                            .expect("unpublished scope")
                            .is_null(),
                        role_case.expected_sql == 200
                    );
                    let job = json!({"run_id":Uuid::now_v7(), "location_id":location, "target":"development", "job_key":"orders", "reason":"Refresh orders", "priority":0});
                    assert_eq!(
                        request(
                            &provider.client,
                            session,
                            (Method::POST, "/api/control/runs"),
                            (&job, &session.csrf)
                        )
                        .await
                        .status()
                        .as_u16(),
                        role_case.expected_job
                    );
                    launched_person_runs += usize::from(role_case.expected_job == 200);
                    let urgent = json!({"run_id":Uuid::now_v7(), "location_id":location, "target":"development", "job_key":"orders", "reason":"Refresh orders first", "priority":1});
                    assert_eq!(
                        request(
                            &provider.client,
                            session,
                            (Method::POST, "/api/control/runs"),
                            (&urgent, &session.csrf)
                        )
                        .await
                        .status()
                        .as_u16(),
                        role_case.expected_prioritised,
                        "a priority above 0 needs run.prioritise"
                    );
                    let accepted = usize::from(role_case.expected_prioritised == 200);
                    launched_person_runs += accepted;
                    prioritised_runs
                        .extend(std::iter::repeat_n(urgent["run_id"].clone(), accepted));
                    for (endpoint, request_body) in
                        [(&path[..], &body), ("/api/control/runs", &job)]
                    {
                        assert_eq!(
                            forged_request(
                                &provider.client,
                                session,
                                (Method::POST, endpoint),
                                request_body
                            )
                            .await
                            .status(),
                            StatusCode::UNAUTHORIZED
                        );
                    }
                    for machine_path in [
                        format!("/api/locations/{location}/targets/development/snapshots"),
                        format!(
                            "/api/locations/{location}/work/{}",
                            evaluation.evaluation_id
                        ),
                        format!(
                            "/api/locations/{location}/targets/development/runs/{}/recall/output_tail?invocation=scheduler/{}",
                            seed_run.run_id, seed_run.run_id
                        ),
                        format!(
                            "/api/locations/{location}/targets/development/runs/{}/recall/artifacts?invocation=scheduler/{}",
                            seed_run.run_id, seed_run.run_id
                        ),
                    ] {
                        assert_eq!(
                            request(
                                &provider.client,
                                session,
                                (Method::GET, &machine_path),
                                (&Value::Null, &session.csrf)
                            )
                            .await
                            .status(),
                            StatusCode::UNAUTHORIZED
                        );
                    }
                }
                expected_work += usize::from(role_case.expected_connection == 200) * sessions.len();
                expected_runs += usize::from(role_case.expected_job == 200) * sessions.len();
                expected_runs +=
                    usize::from(role_case.expected_prioritised == 200) * sessions.len();
                assert_eq!(
                    queue_counts(store).await,
                    json!({"work":expected_work,"runs":expected_runs,"claims":0})
                );
                for role in role_case.role.iter().copied() {
                    assign_builtin_role::<Action>(
                        &replica,
                        (&context, admin_session.identity.principal_id),
                        &RoleAssignmentRequest {
                            principal_id: person,
                            role: role.into(),
                            location_id: None,
                            target: None,
                            revoke: true,
                        },
                    )
                    .await
                    .expect("revoke through independent store");
                }
                for session in &sessions {
                    assert_eq!(
                        request(
                            &provider.client,
                            session,
                            (Method::GET, &sql_path),
                            (&Value::Null, "")
                        )
                        .await
                        .status(),
                        StatusCode::FORBIDDEN
                    );
                    assert_eq!(
                        request(
                            &provider.client,
                            session,
                            (Method::POST, &path),
                            (&last_request, &session.csrf)
                        )
                        .await
                        .status(),
                        StatusCode::FORBIDDEN
                    );
                    assert_eq!(
                        request(
                            &provider.client,
                            session,
                            (
                                Method::GET,
                                &format!(
                                    "{path}/{}",
                                    last_request["request_id"].as_str().expect("request ID")
                                )
                            ),
                            (&Value::Null, &session.csrf)
                        )
                        .await
                        .status(),
                        StatusCode::FORBIDDEN
                    );
                    assert_eq!(
                        request(
                            &provider.client,
                            session,
                            (Method::GET, &metadata),
                            (&Value::Null, &session.csrf)
                        )
                        .await
                        .status(),
                        StatusCode::FORBIDDEN
                    );
                }
                assert_eq!(
                    queue_counts(store).await,
                    json!({"work":expected_work,"runs":expected_runs,"claims":0})
                );
            }
            assert!(
                listed_person_runs > 0,
                "a person-launched run was listed and checked"
            );
            assert!(
                listed_seed_runs > 0,
                "the system-requested run was listed and checked"
            );
            assign_builtin_role::<Action>(
                &replica,
                (&context, admin_session.identity.principal_id),
                &RoleAssignmentRequest {
                    principal_id: person,
                    role: dagnet_auth::access::models::BuiltinRole::Developer.into(),
                    location_id: Some(location),
                    target: Some("development".into()),
                    revoke: false,
                },
            )
            .await
            .expect("scoped developer");
            crate::api::tests::node_sql_helpers::node_sql_boundaries(
                store,
                (&provider.client, &sessions[0]),
                (location, published.snapshot_id),
                (&input, &sql_input),
            )
            .await;
            for session in &sessions {
                let result = request(
                    &provider.client,
                    session,
                    (
                        Method::GET,
                        &format!(
                            "{path}/{}",
                            last_request["request_id"].as_str().expect("accepted ID")
                        ),
                    ),
                    (&Value::Null, &session.csrf),
                )
                .await;
                assert_eq!(result.status(), StatusCode::OK);
                assert_eq!(
                    result
                        .json::<Value>()
                        .await
                        .expect("actual connection record")["request_json"]["request_id"],
                    last_request["request_id"]
                );
                for other in [
                    path.replace("development", "preview"),
                    path.replace(&location.to_string(), &Uuid::now_v7().to_string()),
                ] {
                    assert_eq!(
                        request(
                            &provider.client,
                            session,
                            (Method::POST, &other),
                            (&last_request, &session.csrf)
                        )
                        .await
                        .status(),
                        StatusCode::FORBIDDEN
                    );
                    assert_eq!(
                        request(
                            &provider.client,
                            session,
                            (
                                Method::GET,
                                &format!(
                                    "{other}/{}",
                                    last_request["request_id"].as_str().expect("ID")
                                )
                            ),
                            (&Value::Null, &session.csrf)
                        )
                        .await
                        .status(),
                        StatusCode::FORBIDDEN
                    );
                }
                let sensor_work = request(
                    &provider.client,
                    session,
                    (Method::GET, &format!("{path}/{}", evaluation.evaluation_id)),
                    (&Value::Null, &session.csrf),
                )
                .await;
                assert_eq!(sensor_work.status(), StatusCode::OK);
                assert_eq!(
                    sensor_work
                        .json::<Value>()
                        .await
                        .expect("hidden sensor work"),
                    Value::Null
                );
            }
            assert_eq!(
                queue_counts(store).await,
                json!({"work":expected_work,"runs":expected_runs,"claims":0})
            );
            for session in sessions {
                stop_api(session.api).await;
            }
            stop_provider(provider).await;
            close_store(replica).await;
            close_test_store(fixture).await;
        });
    }
}
