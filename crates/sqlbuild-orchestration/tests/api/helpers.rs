use crate::runs::models::SqlRunHost;
use std::time::Duration;

use crate::api::main::serve_api::serve_api;
use crate::api::tests::test_types::{LaunchedRun, TestApi};
use crate::platform::models::{
    LocationHealth, WarehouseReadFailure, WarehouseSyncFailure, WarehouseSyncProgress,
};
use crate::runs::models::JobRunRequest;
use crate::runs::tests::test_types::ExactKeyPlanner;
use crate::warehouse_metadata::models::{WarehouseHistoryKind, WarehouseStateLocation};
use chrono::Utc;
use dagnet_api::tls::main::client_builder::client_builder;
use dagnet_core::digest::main::sha256_hex::sha256_hex;
use dagnet_server::api::models::ApiAuthentication;
use dagnet_server::changes::models::ChangeTopic;
use dagnet_server::changes::types::ChangeMessage;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter, TransactionMode};
use serde_json::{Value, json};
use uuid::Uuid;

pub(crate) async fn start_api(store: &ControlStore) -> TestApi {
    start_api_with_authentication(store, ApiAuthentication::default()).await
}

pub(crate) async fn start_api_with_authentication(
    store: &ControlStore,
    authentication: ApiAuthentication,
) -> TestApi {
    start_api_with_facts(store, authentication, Default::default()).await
}

pub(crate) async fn start_api_with_facts(
    store: &ControlStore,
    authentication: ApiAuthentication,
    facts: crate::api::models::ServerFacts,
) -> TestApi {
    start_api_on(store, "127.0.0.1:0", (authentication, facts)).await
}

/// An API bound to `bind`, reached over IPv4 loopback.
pub(crate) async fn start_api_on(
    store: &ControlStore,
    bind: &str,
    (authentication, facts): (ApiAuthentication, crate::api::models::ServerFacts),
) -> TestApi {
    let listener = tokio::net::TcpListener::bind(bind)
        .await
        .expect("isolated API socket");
    let port = listener.local_addr().expect("API address").port();
    let url = format!("http://127.0.0.1:{port}");
    let (shutdown, signal) = tokio::sync::oneshot::channel();
    let store = store.clone();
    let task = tokio::spawn(serve_api(
        store,
        listener,
        (
            authentication,
            (Vec::new(), std::sync::Arc::new(ExactKeyPlanner)),
            facts,
        ),
        (|| {}, async {
            let _ = signal.await;
        }),
    ));
    let client = client_builder()
        .timeout(Duration::from_secs(1))
        .build()
        .expect("HTTP client");
    tokio::time::timeout(Duration::from_secs(5), async {
        for _ in 0..250 {
            assert!(!task.is_finished(), "API failed during startup");
            tokio::time::sleep(Duration::from_millis(20)).await;
            let Ok(response) = client
                .get(format!("{url}/api/openapi.json"))
                .send()
                .await
                .and_then(reqwest::Response::error_for_status)
            else {
                continue;
            };
            drop(response);
            return;
        }
        panic!("API exhausted readiness attempts");
    })
    .await
    .expect("API becomes ready");
    TestApi {
        url,
        shutdown,
        task,
    }
}

pub(crate) async fn stop_api(api: TestApi) {
    api.shutdown.send(()).expect("request API shutdown");
    tokio::time::timeout(Duration::from_secs(2), api.task)
        .await
        .expect("prompt API shutdown")
        .expect("join API server")
        .expect("API server stopped cleanly");
}

pub(crate) async fn read_json(
    client: &reqwest::Client,
    (url, bearer): (&str, &str),
) -> serde_json::Value {
    let response = client
        .get(url)
        .bearer_auth(bearer)
        .header(
            crate::releases::constants::VERSION_HEADER,
            crate::releases::constants::TEST_RELEASE,
        )
        .send()
        .await
        .expect("HTTP read");
    assert_eq!(response.status(), reqwest::StatusCode::OK);
    assert_eq!(response.headers()["cache-control"], "no-store");
    response.json().await.expect("typed JSON response")
}

/// Send `GET <path>` byte for byte, so no client normalises dot segments, slashes or encodings.
pub(crate) fn raw_get(address: &str, path: &str) -> (u16, String) {
    use std::io::{Read, Write};
    let mut stream = std::net::TcpStream::connect(address).expect("raw socket");
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n"
    )
    .expect("raw request");
    let mut response = String::new();
    stream.read_to_string(&mut response).expect("raw response");
    let (head, body) = response.split_once("\r\n\r\n").expect("HTTP head");
    let status = head
        .split(' ')
        .nth(1)
        .expect("status")
        .parse()
        .expect("numeric status");
    (status, body.to_owned())
}

/// Gzip members that decompress to a JSON string field longer than the decompressed bound.
pub(crate) fn gzip_bomb() -> Vec<u8> {
    let filler =
        dagnet_store::store::main::compress::compress(&vec![b'a'; 1024 * 1024]).expect("gzip");
    let mut body = dagnet_store::store::main::compress::compress(br#"{"padding":""#).expect("gzip");
    for _ in 0..=dagnet_api::api::constants::DECOMPRESSED_BODY_BYTES / (1024 * 1024) {
        body.extend_from_slice(&filler);
    }
    body
}

/// Plain JSON one byte longer than the wire bound.
pub(crate) fn oversized_json() -> Vec<u8> {
    let mut body = br#"{"padding":""#.to_vec();
    body.resize(dagnet_api::api::constants::BODY_BYTES - 1, b'a');
    body.extend_from_slice(br#""}"#);
    body
}

pub(crate) fn gzipped_empty_object() -> Vec<u8> {
    dagnet_store::store::main::compress::compress(b"{}").expect("gzip")
}

pub(crate) fn not_gzip() -> Vec<u8> {
    b"{}".to_vec()
}

/// A DuckShop-10k-sized snapshot whose plain JSON is larger than the wire bound.
pub(crate) fn large_snapshot(location_id: uuid::Uuid) -> crate::snapshots::models::SnapshotInput {
    let mut input = crate::runs::tests::helpers::snapshot(location_id);
    input.nodes = (0..10_282)
        .map(|index| {
            let sql = format!(
                "select {index} as order_id, '{}' as note from orders_{index}",
                "x".repeat(3_400)
            );
            (
                format!("model:orders_{index}"),
                crate::snapshots::models::SnapshotNode {
                    kind: "model".into(),
                    definition: serde_json::json!({"materialization": "table"}),
                    raw_sql: Some(sql.clone()),
                    compiled_sql: Some(sql),
                    python_source: None,
                },
            )
        })
        .collect();
    input
}

/// Each `job_concurrency_limit_capped` observation's warnings, with the generation and event ID they carry.
pub(crate) fn job_concurrency_limit_capped(
    observations: &[crate::platform::models::LocationHealthObservation],
) -> Vec<(
    i64,
    uuid::Uuid,
    dagnet_server::location_health::models::JobConcurrencyCapWarning,
)> {
    let mut warnings = Vec::new();
    for observation in observations {
        let health = serde_json::to_value(&observation.report.health).expect("health as JSON");
        let jobs: Vec<dagnet_server::location_health::models::JobConcurrencyCapWarning> =
            serde_json::from_value(health.get("jobs").cloned().unwrap_or_default())
                .unwrap_or_default();
        let generation = health["generation"].as_i64().unwrap_or_default();
        warnings.extend(
            jobs.into_iter()
                .map(|warning| (generation, observation.report.event_id, warning)),
        );
    }
    warnings
}

/// A sync report of the reader session on the seeded `development` target: failing, or done.
pub(crate) fn sync_report(
    session_id: Uuid,
    (failure, completed): (Option<WarehouseSyncFailure>, bool),
) -> crate::platform::models::LocationHealthReport {
    crate::platform::models::LocationHealthReport {
        event_id: Uuid::now_v7(),
        session_id,
        target: "development".into(),
        health: LocationHealth::WarehouseSync {
            generation: 1,
            location: WarehouseStateLocation {
                database: None,
                schema: "main".into(),
            },
            table: WarehouseHistoryKind::ALL[0],
            failure,
            records_sent: 0,
            elapsed_millis: 10,
            error: failure.map(|_| "IP is not allowed to access the warehouse".into()),
            read_failure: failure.map(|_| WarehouseReadFailure::Unreachable {}),
            page_limit: None,
            progress: Some(WarehouseSyncProgress {
                position: 14,
                kinds: 14,
                rows: 2446,
                elapsed_millis: 23_200,
                completed,
                halted: false,
            }),
            next_sync_at: None,
            mirrored_records: None,
            failing_since: failure.map(|_| Utc::now()),
            retry_at: None,
            retry_seconds: None,
        },
    }
}

/// `target` of `location_id` checks in now, as a running location does, so work may be asked of it.
pub(crate) async fn check_in(store: &ControlStore, location_id: Uuid, target: &str) {
    crate::platform::main::health::report_location_health::report_location_health(
        store,
        location_id,
        &crate::platform::models::LocationHealthReport {
            event_id: Uuid::now_v7(),
            session_id: Uuid::now_v7(),
            target: target.to_owned(),
            health: crate::platform::models::LocationHealth::Heartbeat {},
        },
    )
    .await
    .expect("check in");
}

/// One audit result as the executor publishes it, its kept rows in `evidence`.
pub(crate) fn audit_completed_event(
    (name, definition, result_id): (&str, &str, &str),
    (outcome, violations): (&str, i64),
    evidence: Value,
) -> String {
    let payload = json!({
        "audit_name": name, "audit_definition_name": definition, "binding_key": format!("b-{name}"),
        "result_id": result_id, "outcome": outcome, "severity": "error", "evaluation_mode": "violations",
        "attachment_kind": "column", "attached_target_kind": "model", "attached_target_name": "orders",
        "violation_count": violations, "executed_sql": "SELECT 1", "sql_digest": "d", "reused": false,
        "evidence_count": evidence.as_array().map_or(0, Vec::len),
        "evidence_truncated": violations > 2, "evidence": evidence,
    });
    json!({
        "event_id": format!("event-{result_id}"), "occurred_at": "2026-01-02T03:04:05Z",
        "event_type": "audit_completed", "producer": "sqlbuild", "schema_version": 1, "payload": payload,
    })
    .to_string()
}

/// `event` as the executor writes a failure its build let through (`ignore_audit_failures`).
pub(crate) fn ignored_audit_event(event: &str) -> String {
    let mut event: Value = serde_json::from_str(event).expect("event JSON");
    event["payload"]["ignored"] = json!(true);
    event.to_string()
}

/// What `read` returns, and the transactions it began in order.
pub(crate) async fn begun<T>(
    read: impl std::future::Future<Output = T>,
) -> (T, Vec<dagnet_store::store::models::TransactionMode>) {
    dagnet_store::store::testing::TRANSACTIONS
        .scope(std::cell::RefCell::new(Vec::new()), async {
            let value = read.await;
            (
                value,
                dagnet_store::store::testing::TRANSACTIONS.with(std::cell::RefCell::take),
            )
        })
        .await
}

/// `work`'s value and each transaction it began, in order, by mode with the statements it issued.
pub(crate) async fn turns<T>(
    work: impl std::future::Future<Output = T>,
) -> (
    T,
    Vec<(dagnet_store::store::models::TransactionMode, usize)>,
) {
    use dagnet_store::store::testing::{STATEMENTS, TURNS};
    let recorded = TURNS.scope(std::cell::RefCell::new(Vec::new()), async {
        let value = Box::pin(work).await;
        (value, TURNS.with(std::cell::RefCell::take))
    });
    STATEMENTS.scope(std::cell::Cell::new(0), recorded).await
}

/// The most statements any writer turn in `turns` issued.
pub(crate) fn widest_writer_turn(
    turns: &[(dagnet_store::store::models::TransactionMode, usize)],
) -> usize {
    turns
        .iter()
        .filter(|(mode, _)| *mode != dagnet_store::store::models::TransactionMode::Read)
        .map(|(_, statements)| *statements)
        .max()
        .unwrap_or(0)
}

/// A run on `backend` claimed under a credential, then given a new one as a relaunch is: whether a report from a worker holding the earlier credential is refused as unauthenticated, and whether the same report on the new credential is applied; `None` without the backend.
pub(crate) async fn reports_after_reissue(
    backend: crate::control_store::tests::store_test_types::Backend,
) -> Option<(bool, bool, bool, bool)> {
    use crate::runs::models::{RunChange, RunChangeRequest};
    use crate::scheduler::tests::contracts::helpers::{acquire_lease, hold_lease};
    use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
    use crate::store_migrations::main::migrate_store::migrate_store;
    use crate::worker::errors::WorkerError;
    use crate::worker::main::connect_worker::connect_worker;
    use dagnet_auth::credentials::main::tokens::issue_token::issue_token;
    use dagnet_auth::credentials::main::tokens::reissue_run_token::reissue_run_token;
    use dagnet_auth::credentials::models::{AuditContext, CredentialScope};
    use dagnet_server::runs::main::execution::change_run::change_run;
    use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
    use dagnet_server::runs::main::liveness::observe_run::observe_run;
    use dagnet_server::runs::models::RunAuthority;
    let fixture = crate::control_store::tests::store_helpers::open_test_store(backend).await?;
    let store = &fixture.store;
    migrate_store(store).await.expect("migrate");
    let location = crate::authorization::tests::location_helpers::create_location(
        store,
        "orders",
        "test-admin",
    )
    .await
    .expect("location");
    let publication = publish_snapshot(store, &crate::runs::tests::helpers::snapshot(location))
        .await
        .expect("publish");
    crate::runs::tests::helpers::queue(
        store,
        &crate::runs::tests::helpers::request(
            (location, publication.snapshot_id),
            1,
            0,
            &["orders"],
        ),
    )
    .await;
    let lease = acquire_lease(store, (Uuid::now_v7(), None))
        .await
        .expect("acquire")
        .expect("leader");
    let holder = hold_lease(store, &lease);
    let claim =
        claim_next_run::<SqlRunHost>(store, &lease, &std::collections::BTreeMap::new(), None)
            .await
            .expect("claim")
            .expect("work");
    let identity = (claim.request.run_id, claim.claim_id);
    let context = AuditContext {
        actor: "scheduler/test".into(),
        granting_role: "scheduler".into(),
        request_id: claim.claim_id,
        ip_address: None,
    };
    let expires_at = Utc::now() + chrono::Duration::hours(1);
    let earlier = issue_token(
        store,
        &context,
        CredentialScope::Run {
            run_id: identity.0,
            claim_id: identity.1,
        },
        expires_at,
    )
    .await
    .expect("first launch's credential");
    change_run::<SqlRunHost>(
        store,
        RunAuthority::Scheduler(&lease),
        &RunChangeRequest {
            event_id: Uuid::new_v5(&identity.1, b"launch-interrupted-2"),
            run_id: identity.0,
            claim_id: Some(identity.1),
            change: RunChange::LaunchInterrupted {
                attempt: 2,
                max_attempts: 3,
            },
        },
    )
    .await
    .expect("the first launch's interruption");
    let interrupted_while_waiting = observe_run::<RunChangeRequest>(store, identity.0)
        .await
        .expect("observe the waiting run")
        .launch_interrupted_at
        .is_some();
    let relaunched = reissue_run_token(store, &context, identity, expires_at)
        .await
        .expect("relaunch's credential");
    let api = start_api(store).await;
    let started = Uuid::new_v5(&identity.1, b"worker-started");
    let refused = matches!(
        connect_worker(&api.url, &earlier.bearer, identity)
            .expect("earlier worker client")
            .report(started, RunChange::Started)
            .await,
        Err(WorkerError::Rejected(reqwest::StatusCode::UNAUTHORIZED))
    );
    let applied = connect_worker(&api.url, &relaunched.bearer, identity)
        .expect("relaunched worker client")
        .report(started, RunChange::Started)
        .await
        .expect("the relaunched worker reports");
    let interrupted_once_started = observe_run::<RunChangeRequest>(store, identity.0)
        .await
        .expect("observe the started run")
        .launch_interrupted_at
        .is_some();
    stop_api(api).await;
    holder.abort();
    crate::control_store::tests::store_helpers::close_test_store(fixture).await;
    Some((
        refused,
        applied,
        interrupted_while_waiting,
        interrupted_once_started,
    ))
}

/// How many work refusals the server has recorded.
pub(crate) async fn refusals(store: &ControlStore) -> usize {
    let transaction = begin(store, TransactionMode::Read).await.expect("read");
    let (transaction, rows) = query(
        transaction,
        "SELECT event_id FROM sqb_security_audit WHERE action='location.work_refused'",
        vec![],
    )
    .await
    .expect("refusals");
    commit(transaction).await.expect("read refusals");
    rows.len()
}

/// Whether the `development` target of `location_id` is a work-refused problem now.
pub(crate) async fn refused(store: &ControlStore, location_id: Uuid) -> bool {
    let transaction = begin(store, TransactionMode::Read).await.expect("read");
    let (transaction, rows) =
        dagnet_server::api::main::machine::refused_targets::refused_targets(transaction)
            .await
            .expect("refusals");
    commit(transaction).await.expect("read problems");
    rows.iter().any(|row| {
        row["location_id"] == serde_json::json!(location_id) && row["target"] == "development"
    })
}

/// Moves every recorded refusal past the grace period and the repeat window.
pub(crate) async fn age_refusals(store: &ControlStore) {
    let transaction = begin(store, TransactionMode::Write).await.expect("age");
    let refused_at = transaction.now - chrono::TimeDelta::seconds(90);
    let (transaction, _) = query(
        transaction,
        "UPDATE sqb_security_audit SET occurred_at=$1 WHERE action='location.work_refused'",
        vec![Parameter::Time(refused_at)],
    )
    .await
    .expect("aged refusals");
    commit(transaction).await.expect("age refusals");
}

/// A run of `orders` on a freshly migrated `store`, claimed by a scheduler that keeps its lease and launched, with a worker token for it.
pub(crate) async fn launched_run(store: &ControlStore) -> LaunchedRun {
    use crate::authorization::tests::location_helpers::create_location;
    use crate::runs::models::{RunChange, RunChangeRequest};
    use crate::runs::tests::helpers::{queue, request, snapshot};
    use crate::scheduler::tests::contracts::helpers::{acquire_lease, hold_lease};
    use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
    use crate::store_migrations::main::migrate_store::migrate_store;
    use dagnet_auth::credentials::main::tokens::issue_token::issue_token;
    use dagnet_auth::credentials::models::{AuditContext, CredentialScope};
    use dagnet_server::runs::main::execution::change_run::change_run;
    use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
    use dagnet_server::runs::models::RunAuthority;

    migrate_store(store).await.expect("migrate");
    let location = create_location(store, "orders", "test-admin")
        .await
        .expect("location");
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
    let claim =
        claim_next_run::<SqlRunHost>(store, &lease, &std::collections::BTreeMap::new(), None)
            .await
            .expect("claim")
            .expect("work");
    let identity = (claim.request.run_id, claim.claim_id);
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
    let token = issue_token(
        store,
        &AuditContext {
            actor: "test-admin".into(),
            granting_role: "admin".into(),
            request_id: Uuid::now_v7(),
            ip_address: None,
        },
        CredentialScope::Run {
            run_id: identity.0,
            claim_id: identity.1,
        },
        Utc::now() + chrono::Duration::hours(1),
    )
    .await
    .expect("worker token");
    LaunchedRun {
        location,
        baseline,
        identity,
        bearer: token.bearer,
        holder,
    }
}

/// What someone with view.sql reads: one Python reader, then every variable with its values.
pub(crate) fn read_back_view() -> Value {
    json!([1, [
        {"name": "batch_size", "declared": false, "description": null, "allowed": null, "project_default": null, "target_value": null, "jobs": [{"job": "nightly", "value": 500}], "read_by": 0},
        {"name": "currency", "declared": false, "description": null, "allowed": null, "project_default": null, "target_value": null, "jobs": [], "read_by": 1},
        {"name": "lookback_days", "declared": true, "description": "Days of orders to reload.", "allowed": [3, 7, 14], "project_default": 3, "target_value": null, "jobs": [{"job": "nightly", "value": 7}], "read_by": 2},
        {"name": "region", "declared": true, "description": null, "allowed": null, "project_default": "eu", "target_value": "us", "jobs": [], "read_by": 0},
    ]])
}

/// What someone without view.sql reads: every name, with values and allowed lists withheld.
pub(crate) fn withheld_view() -> Value {
    json!([
        ["batch_size", null, null, null, [{"job": "nightly", "value": "[REDACTED]"}]],
        ["currency", null, null, null, []],
        ["lookback_days", null, "[REDACTED]", null, [{"job": "nightly", "value": "[REDACTED]"}]],
        ["region", null, "[REDACTED]", "[REDACTED]", []],
    ])
}

/// The target's change signal, as a build or publication sends it.
pub(crate) fn node_status_signal(location_id: Uuid) -> ChangeMessage {
    ChangeMessage::Changed {
        location_id,
        target_hash: sha256_hex(b"development"),
        topic: ChangeTopic::NodeStatus,
    }
}

/// A manual run of `job` on the development target.
pub(crate) fn job_request(location: Uuid, job: &str) -> JobRunRequest {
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
