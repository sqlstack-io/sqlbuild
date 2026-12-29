//! Advance persisted liveness, not the scheduler clock, to exercise real monitoring transactions.

use crate::runs::models::SqlRunHost;
use std::collections::BTreeMap;

use crate::runs::models::{RunChange, RunChangeRequest, RunClaim, RunRequest};
use chrono::{TimeDelta, Utc};
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_server::runs::main::execution::change_run::change_run;
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use dagnet_server::runs::models::RunAuthority;
use dagnet_store::store::models::ControlStore;
use uuid::Uuid;

use crate::runs::tests::helpers::queue;

/// A real worker credential and HTTP request for a running claim.
pub(crate) async fn worker_heartbeat(
    store: &ControlStore,
    url: &str,
    claim: &RunClaim,
) -> reqwest::RequestBuilder {
    use dagnet_auth::credentials::main::tokens::issue_token::issue_token;
    use dagnet_auth::credentials::models::{AuditContext, CredentialScope};
    let run_id = claim.request.run_id;
    let worker = issue_token(
        store,
        &AuditContext {
            actor: "test-admin".into(),
            granting_role: "admin".into(),
            request_id: Uuid::now_v7(),
            ip_address: None,
        },
        CredentialScope::Run {
            run_id,
            claim_id: claim.claim_id,
        },
        Utc::now() + TimeDelta::hours(1),
    )
    .await
    .expect("worker credential");
    dagnet_api::tls::main::client_builder::client_builder()
        .build()
        .expect("HTTP client")
        .post(format!("{url}/api/runs/{run_id}/heartbeat"))
        .bearer_auth(worker.bearer)
        .header(
            crate::releases::constants::VERSION_HEADER,
            crate::releases::constants::TEST_RELEASE,
        )
}

pub(crate) async fn start_run(
    store: &ControlStore,
    lease: &SchedulerLease,
    input: &RunRequest,
) -> RunClaim {
    queue(store, input).await;
    let claim = claim_next_run::<SqlRunHost>(store, lease, &BTreeMap::new(), None)
        .await
        .expect("claim queued run")
        .expect("run available");
    assert_eq!(claim.request.run_id, input.run_id);
    change_run::<SqlRunHost>(
        store,
        RunAuthority::RunProcess {
            run_id: input.run_id,
            claim_id: claim.claim_id,
        },
        &RunChangeRequest {
            event_id: Uuid::now_v7(),
            run_id: input.run_id,
            claim_id: Some(claim.claim_id),
            change: RunChange::Started,
        },
    )
    .await
    .expect("start claimed worker");
    claim
}

pub(crate) async fn age_heartbeat(store: &ControlStore, run_id: Uuid, seconds: i64) {
    let timestamp = Utc::now() - TimeDelta::seconds(seconds);
    let ControlStore::Postgres(dagnet_store::store::models::PostgresStore { pool, .. }) = store
    else {
        let ControlStore::Sqlite(path) = store else {
            unreachable!()
        };
        rusqlite::Connection::open(path)
            .expect("open liveness fixture")
            .execute(
                "UPDATE sqb_runs SET last_heartbeat_at=?1 WHERE run_id=?2",
                rusqlite::params![
                    timestamp.to_rfc3339_opts(chrono::SecondsFormat::Micros, true),
                    run_id.to_string()
                ],
            )
            .expect("age SQLite heartbeat");
        return;
    };
    sqlx_core::query::query("UPDATE sqb_runs SET last_heartbeat_at=$1 WHERE run_id=$2")
        .bind(timestamp)
        .bind(run_id)
        .execute(pool)
        .await
        .expect("age PostgreSQL heartbeat");
}

/// On a fresh `backend` store, `stale` running snapshot_files fall silent and one monitor pass observes them: how many it marked, and the statements each of its writer turns issued.
pub(crate) async fn monitor_turn_cost(
    backend: crate::control_store::tests::store_test_types::Backend,
    stale: usize,
) -> (usize, usize) {
    let fixture = crate::control_store::tests::store_helpers::open_test_store(backend)
        .await
        .expect("required backend");
    let store = &fixture.store;
    crate::store_migrations::main::migrate_store::migrate_store(store)
        .await
        .expect("migrate");
    let location = crate::authorization::tests::location_helpers::create_location(
        store,
        "orders",
        "test-admin",
    )
    .await
    .expect("location");
    let published = crate::snapshots::main::publication::publish_snapshot::publish_snapshot(
        store,
        &crate::runs::tests::helpers::snapshot(location),
    )
    .await
    .expect("snapshot");
    let elected =
        crate::scheduler::tests::contracts::helpers::acquire_lease(store, (Uuid::now_v7(), None))
            .await
            .expect("elect")
            .expect("leader");
    let lease =
        crate::control_store::tests::lease_helpers::extend_lease_through_test(store, elected).await;
    for index in 0..stale {
        let mut input = crate::runs::tests::helpers::request(
            (location, published.snapshot_id),
            index as u128 + 1,
            0,
            &["orders"],
        );
        input.write_set.clear();
        start_run(store, &lease, &input).await;
        age_heartbeat(store, input.run_id, 50).await;
    }
    let ((marked, turns), statements) = dagnet_store::store::testing::STATEMENTS
        .scope(std::cell::Cell::new(0), async {
            let observed = crate::api::tests::helpers::begun(
                dagnet_server::runs::main::execution::monitor_runs::monitor_runs::<
                    crate::runs::models::SqlRunHost,
                >(store, &lease),
            )
            .await;
            (
                observed,
                dagnet_store::store::testing::STATEMENTS.with(std::cell::Cell::get),
            )
        })
        .await;
    let writes = turns
        .iter()
        .filter(|mode| matches!(mode, dagnet_store::store::models::TransactionMode::Write))
        .count();
    crate::control_store::tests::store_helpers::close_test_store(fixture).await;
    (marked.expect("monitor pass"), statements / writes)
}
