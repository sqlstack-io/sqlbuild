use std::sync::atomic::Ordering;
use std::time::Duration;

use chrono::Utc;
use reqwest::StatusCode;
use sqlbuild_recall::records::models::ServerRequestFacts;
use uuid::Uuid;

use crate::api::models::ServerFacts;
use crate::api::tests::helpers::{start_api_with_facts, stop_api};
use crate::api::tests::test_types::RecordedRequest;
use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store};
use crate::control_store::tests::store_test_types::Backend;
use crate::health::main::record_server_requests::record_server_requests;
use crate::health::models::ServerRequestThreshold;
use crate::runs::tests::helpers::snapshot;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_api::tls::main::client_builder::client_builder;
use dagnet_auth::credentials::main::tokens::issue_token::issue_token;
use dagnet_auth::credentials::models::{AuditContext, CredentialScope};
use dagnet_server::api::models::ApiAuthentication;
use dagnet_server::health::models::ServerHealth;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::main::write::write;
use dagnet_store::store::models::{ControlStore, Parameter, TransactionMode};

const ROUTE: &str = "/api/locations/{location_id}/targets/{target}/snapshots";

/// A SQLite trigger that aborts every insert into Recall's table, so the store refuses each row while reads still work.
pub(crate) const REFUSE_ROWS: &[&str] = &[
    "CREATE TRIGGER refuse_server_requests BEFORE INSERT ON recall_server_requests \
     BEGIN SELECT RAISE(ABORT, 'refused'); END",
];

/// A PostgreSQL trigger that holds every insert into Recall's table for a second, so a request's row is still being stored when the server stops.
pub(crate) const SLOW_ROWS: &[&str] = &[
    "CREATE FUNCTION slow_server_requests() RETURNS trigger LANGUAGE plpgsql AS \
     'BEGIN PERFORM pg_sleep(1); RETURN NEW; END'",
    "CREATE TRIGGER slow_server_requests BEFORE INSERT ON recall_server_requests \
     FOR EACH ROW EXECUTE FUNCTION slow_server_requests()",
];

/// The row a location's snapshot read leaves.
pub(crate) fn snapshot_read() -> RecordedRequest {
    RecordedRequest {
        method: "GET".into(),
        path: "/api/locations/{location_id}/targets/development/snapshots".into(),
        status: Some(200),
        person_id: None,
        target: Some("development".into()),
        names_server_and_snapshot: true,
        counted: true,
    }
}

/// A location reads its current snapshot, with a query string, from a server recording requests at `threshold`, after running `store_setup` on the store. Returns the read's status, the rows Recall kept of its route, and the requests the server dropped, read once the server stopped right after the read.
pub(super) async fn server_request_rows(
    backend: Backend,
    (threshold, store_setup): (Option<Duration>, &[&str]),
) -> Option<(StatusCode, Vec<RecordedRequest>, u64)> {
    let fixture = open_test_store(backend).await?;
    let store = &fixture.store;
    migrate_store(store).await.expect("migrate");
    let location_id = create_location(store, "orders", "test-admin")
        .await
        .expect("location");
    let published = publish_snapshot(store, &snapshot(location_id))
        .await
        .expect("orders snapshot");
    let token = issue_token(
        store,
        &AuditContext {
            actor: "test-admin".into(),
            granting_role: "admin".into(),
            request_id: Uuid::now_v7(),
            ip_address: None,
        },
        CredentialScope::Location { location_id },
        Utc::now() + chrono::Duration::hours(1),
    )
    .await
    .expect("location credential");
    let health = ServerHealth::new(crate::releases::constants::TEST_RELEASE, false);
    let api = start_api_with_facts(
        store,
        ApiAuthentication::default(),
        ServerFacts {
            server_request_threshold: threshold
                .map_or_else(ServerRequestThreshold::default, ServerRequestThreshold),
            health: health.clone(),
            ..ServerFacts::default()
        },
    )
    .await;
    for statement in store_setup {
        write(store, |transaction| async {
            let (transaction, _) = query(transaction, statement, vec![]).await?;
            Ok((transaction, ()))
        })
        .await
        .expect("store setup");
    }
    let status = client_builder()
        .build()
        .expect("HTTP client")
        .get(format!(
            "{}/api/locations/{location_id}/targets/development/snapshots?cursor=orders-query-token",
            api.url
        ))
        .bearer_auth(&token.bearer)
        .header(
            crate::releases::constants::VERSION_HEADER,
            crate::releases::constants::TEST_RELEASE,
        )
        .send()
        .await
        .expect("snapshot read")
        .status();
    stop_api(api).await;
    let ids = (
        location_id.to_string(),
        health.server_id().to_string(),
        published.snapshot_id.to_string(),
    );
    let rows = recorded(store, &ids).await;
    let dropped = health.dropped_requests.load(Ordering::Relaxed);
    close_test_store(fixture).await;
    Some((status, rows, dropped))
}

/// A Recall writer over PostgreSQL that is stopped while a slowed insert stores one request and two more wait in its queue. Returns the requests it counted as dropped, the `server_requests` rows it left, and whether it finished within half a second of the stop.
pub(super) async fn stopped_writer() -> Option<(u64, usize, bool)> {
    let fixture = open_test_store(Backend::Postgres).await?;
    let store = &fixture.store;
    migrate_store(store).await.expect("migrate");
    for statement in SLOW_ROWS {
        write(store, |transaction| async {
            let (transaction, _) = query(transaction, statement, vec![]).await?;
            Ok((transaction, ()))
        })
        .await
        .expect("store setup");
    }
    let health = ServerHealth::new(crate::releases::constants::TEST_RELEASE, false);
    let (queue, (writer, stop)) = record_server_requests(store.clone(), health.clone());
    let writer = tokio::spawn(writer);
    let request = ServerRequestFacts {
        request_id: Uuid::now_v7().to_string(),
        requested_at: Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Micros, true),
        server_id: health.server_id().to_string(),
        method: "GET".into(),
        route: ROUTE.into(),
        path: "/api/locations/orders/targets/development/snapshots".into(),
        status: Some(200),
        duration_ms: 1.0,
        response_bytes: Some(1),
        person_id: None,
        decode_wait_ms: 0.0,
        decoded_nodes: 0,
        decoded_mib: 0.0,
        store_statements: 1,
        store_ms: 1.0,
        snapshot_id: None,
        target: None,
    };
    queue.send(request.clone()).await.expect("queued");
    tokio::time::sleep(Duration::from_millis(300)).await;
    for _ in 0..2 {
        queue.send(request.clone()).await.expect("queued");
    }
    let stopped_at = std::time::Instant::now();
    stop.send_replace(true);
    writer.await.expect("writer");
    let prompt = stopped_at.elapsed() < Duration::from_millis(500);
    let transaction = begin(store, TransactionMode::Read).await.expect("read");
    let (transaction, rows) = query(transaction, "SELECT 1 FROM server_requests", vec![])
        .await
        .expect("server_requests");
    commit(transaction).await.expect("commit");
    let dropped = health.dropped_requests.load(Ordering::Relaxed);
    close_test_store(fixture).await;
    Some((dropped, rows.len(), prompt))
}

/// The `server_requests` rows of the snapshot route, against the location, server and snapshot `ids`.
async fn recorded(
    store: &ControlStore,
    (location_id, server_id, snapshot_id): &(String, String, String),
) -> Vec<RecordedRequest> {
    let transaction = begin(store, TransactionMode::Read).await.expect("read");
    let (transaction, rows) = query(
        transaction,
        "SELECT method, path, status, person_id, target, server_id, snapshot_id, invocation_id, \
         store_statements, response_bytes FROM server_requests WHERE route=$1",
        vec![Parameter::Text(ROUTE.into())],
    )
    .await
    .expect("server_requests");
    commit(transaction).await.expect("commit");
    let text = |value: &serde_json::Value| value.as_str().map(str::to_owned);
    rows.iter()
        .map(|row| RecordedRequest {
            method: text(&row["method"]).unwrap_or_default(),
            path: text(&row["path"])
                .unwrap_or_default()
                .replace(location_id.as_str(), "{location_id}"),
            status: row["status"].as_i64(),
            person_id: text(&row["person_id"]),
            target: text(&row["target"]),
            names_server_and_snapshot: row["server_id"].as_str() == Some(server_id)
                && row["invocation_id"].as_str() == Some(&format!("server/{server_id}"))
                && row["snapshot_id"].as_str() == Some(snapshot_id),
            counted: row["store_statements"].as_i64() > Some(0)
                && row["response_bytes"].as_i64() > Some(0),
        })
        .collect()
}
