//! Advance persisted liveness, not the scheduler clock, to exercise real monitoring transactions.

use std::collections::BTreeMap;

use crate::runs::main::execution::change_run::change_run;
use crate::runs::main::execution::claim_next_run::claim_next_run;
use crate::runs::models::{RunAuthority, RunChange, RunChangeRequest, RunClaim, RunRequest};
use crate::scheduler::models::SchedulerLease;
use crate::store::models::ControlStore;
use chrono::{TimeDelta, Utc};
use uuid::Uuid;

use crate::runs::tests::helpers::queue;

pub(crate) async fn start_run(
    store: &ControlStore,
    lease: &SchedulerLease,
    input: &RunRequest,
) -> RunClaim {
    queue(store, input).await;
    let claim = claim_next_run(store, lease, &BTreeMap::new(), None)
        .await
        .expect("claim queued run")
        .expect("run available");
    assert_eq!(claim.request.run_id, input.run_id);
    change_run(
        store,
        RunAuthority::Worker {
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
    let ControlStore::Postgres(pool) = store else {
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

/// On a fresh `backend` store, `stale` running workers fall silent and one monitor pass observes them: how many it marked, and the statements each of its writer turns issued.
pub(crate) async fn monitor_turn_cost(
    backend: crate::store::tests::store_test_types::Backend,
    stale: usize,
) -> (usize, usize) {
    let fixture = crate::store::tests::store_helpers::open_test_store(backend)
        .await
        .expect("required backend");
    let store = &fixture.store;
    crate::store::main::migrate_store::migrate_store(store)
        .await
        .expect("migrate");
    let location =
        crate::credentials::tests::location_helpers::create_location(store, "orders", "test-admin")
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
    let lease = crate::store::tests::lease_helpers::extend_lease_through_test(store, elected).await;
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
    let ((marked, turns), statements) = crate::store::_helpers::statement_count::STATEMENTS
        .scope(std::cell::Cell::new(0), async {
            let observed = crate::api::tests::helpers::begun(
                crate::runs::main::execution::monitor_runs::monitor_runs(store, &lease),
            )
            .await;
            (
                observed,
                crate::store::_helpers::statement_count::STATEMENTS.with(std::cell::Cell::get),
            )
        })
        .await;
    let writes = turns
        .iter()
        .filter(|mode| matches!(mode, crate::store::models::TransactionMode::Write))
        .count();
    crate::store::tests::store_helpers::close_test_store(fixture).await;
    (marked.expect("monitor pass"), statements / writes)
}

/// On a fresh `backend` store, a running worker falls silent, then beats while a monitor pass inspects it: its heartbeat's transaction writes the run's row and commits only once the monitor waits on it, or, on SQLite, a moment after the monitor starts. How many runs the pass marked, and the run's status after both.
pub(crate) async fn heartbeat_during_monitoring(
    backend: crate::store::tests::store_test_types::Backend,
) -> (usize, String) {
    use crate::store::main::{begin::begin, commit::commit, query::query};
    use crate::store::models::{Parameter, TransactionMode};

    let fixture = crate::store::tests::store_helpers::open_test_store(backend)
        .await
        .expect("required backend");
    let store = &fixture.store;
    crate::store::main::migrate_store::migrate_store(store)
        .await
        .expect("migrate");
    let location =
        crate::credentials::tests::location_helpers::create_location(store, "orders", "test-admin")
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
    let lease = crate::store::tests::lease_helpers::extend_lease_through_test(store, elected).await;
    let input = crate::runs::tests::helpers::request(
        (location, published.snapshot_id),
        1,
        0,
        &["orders"],
    );
    let claim = start_run(store, &lease, &input).await;
    age_heartbeat(store, input.run_id, 50).await;
    let beating = begin(store, TransactionMode::RowWrite).await.expect("beat");
    let now = beating.now;
    let (beating, beat) = query(
        beating,
        "UPDATE sqb_runs SET last_heartbeat_at=$1 WHERE run_id=$2 AND worker_instance=$3 RETURNING run_id",
        vec![
            Parameter::Time(now),
            Parameter::Id(input.run_id),
            Parameter::Id(claim.claim_id),
        ],
    )
    .await
    .expect("beat the run");
    assert_eq!(beat.len(), 1, "the heartbeat belongs to the run's claim");
    let monitoring = crate::runs::main::execution::monitor_runs::monitor_runs(store, &lease);
    let landing = async {
        match store {
            ControlStore::Postgres(pool) => {
                let waits = "SELECT COUNT(*) FROM pg_stat_activity \
                             WHERE datname=current_database() AND wait_event_type='Lock'";
                let mut blocked: i64 = 0;
                while blocked == 0 {
                    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                    blocked = sqlx_core::query_scalar::query_scalar(waits)
                        .fetch_one(pool)
                        .await
                        .expect("read lock waits");
                }
            }
            ControlStore::Sqlite(_) => {
                tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            }
        }
        commit(beating).await.expect("commit the heartbeat");
    };
    let (marked, ()) = tokio::join!(monitoring, landing);
    let reading = begin(store, TransactionMode::Read).await.expect("read");
    let (reading, rows) = query(
        reading,
        "SELECT status FROM sqb_runs WHERE run_id=$1",
        vec![Parameter::Id(input.run_id)],
    )
    .await
    .expect("read the run");
    commit(reading).await.expect("commit the read");
    let status = rows[0]["status"].as_str().expect("a status").to_owned();
    crate::store::tests::store_helpers::close_test_store(fixture).await;
    (marked.expect("monitor pass"), status)
}
