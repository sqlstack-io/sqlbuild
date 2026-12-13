//! A lease renewal still waiting near the lease's end says what it waits on, and a lost lease says how late its renewal came.

use std::sync::{Arc, PoisonError};
use std::time::Duration;

use chrono::{DateTime, TimeDelta, Utc};
use uuid::Uuid;

use crate::health::main::within_request::within_request;
use crate::health::models::RequestTimings;
use crate::health::tests::helpers::with_server_log;
use crate::scheduler::constants::NEAR_LEASE_END_SECONDS;
use crate::scheduler::main::renew_lease::renew_lease;
use crate::scheduler::models::SchedulerLease;
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::scheduler::tests::contracts::test_types::{LateRenewalTestCase, SlowRenewalTestCase};
use crate::store::main::{begin::begin, commit::commit, migrate_store::migrate_store};
use crate::store::models::{ControlStore, TransactionMode};
use crate::store::tests::clock_helpers::{set_database_clock, with_database_clock};
use crate::store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::store::tests::store_test_types::Backend;

/// The route the writer holding the lock serves.
const HOLDING_ROUTE: &str = "/api/runs/{run_id}/output/batches";

#[test]
fn given_a_renewal_kept_waiting_when_the_lease_nears_its_end_then_it_logs_what_it_waits_on() {
    let test_cases = [
        SlowRenewalTestCase {
            description: "SQLite renews in its writer turn",
            backend: Backend::Sqlite,
            expected_outcome: (
                true,
                1,
                vec![("writer turn".into(), HOLDING_ROUTE.into())],
                true,
            ),
        },
        SlowRenewalTestCase {
            description: "PostgreSQL renews on its lease session",
            backend: Backend::Postgres,
            expected_outcome: (
                true,
                1,
                vec![("lease session".into(), HOLDING_ROUTE.into())],
                true,
            ),
        },
    ];
    // The renewal starts this long before the warning point and is held this long.
    let (warn_after, held) = (Duration::from_millis(300), Duration::from_millis(900));
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("acquire")
                .expect("the only contender leads");
            let near_end = SchedulerLease {
                expires_at: Utc::now()
                    + TimeDelta::seconds(NEAR_LEASE_END_SECONDS)
                    + TimeDelta::from_std(warn_after).expect("delta"),
                ..lease
            };
            let timings: Arc<RequestTimings> = Arc::new(RequestTimings::default());
            *timings.route.lock().unwrap_or_else(PoisonError::into_inner) =
                Some(HOLDING_ROUTE.to_owned());
            let writer = within_request(timings, begin(store, TransactionMode::Write))
                .await
                .expect("a writer takes the lock");
            let row = LeaseRowLock::take(store).await;
            let release = async {
                tokio::time::sleep(held).await;
                row.release().await;
                commit(writer).await.expect("the writer commits");
            };
            let ((renewed, ()), logged) =
                with_server_log(async { tokio::join!(renew_lease(store, &near_end), release) })
                    .await;
            let warnings: Vec<&String> = logged
                .iter()
                .filter(|line| line.starts_with("slow_lease_renewal "))
                .collect();
            let quoted = |line: &str, name: &str| -> String {
                line.split(&format!("{name}=\""))
                    .nth(1)
                    .and_then(|rest| rest.split('"').next())
                    .unwrap_or_default()
                    .to_owned()
            };
            let waited: Vec<u64> = warnings
                .iter()
                .filter_map(|line| {
                    line.split(' ')
                        .find_map(|pair| pair.strip_prefix("waited_ms="))
                        .and_then(|value| value.parse().ok())
                })
                .collect();
            assert_eq!(
                (
                    renewed.is_ok(),
                    warnings.len(),
                    warnings
                        .iter()
                        .map(|line| (quoted(line, "waiting_on"), quoted(line, "writer_holder")))
                        .collect::<Vec<(String, String)>>(),
                    waited.iter().all(|waited| {
                        *waited + 50 >= warn_after.as_millis() as u64
                            && *waited < held.as_millis() as u64
                    }),
                ),
                test_case.expected_outcome,
                "{}: {logged:?}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_lease_renewed_too_late_when_it_is_fenced_then_the_log_says_how_late() {
    let expired = "scheduler_fenced step=\"renewing the scheduler lease\" run_id=- lease=expired last_renewal_ms_ago=42000 expired_ms_ago=12000";
    let taken_over = "scheduler_fenced step=\"renewing the scheduler lease\" run_id=- lease=taken_over last_renewal_ms_ago=42000 expired_ms_ago=12000";
    let test_cases = [
        LateRenewalTestCase {
            description: "SQLite, the lease lapsed",
            backend: Backend::Sqlite,
            takeovers: 0,
            expected_lines: vec![expired.to_owned()],
        },
        LateRenewalTestCase {
            description: "PostgreSQL, the lease lapsed",
            backend: Backend::Postgres,
            takeovers: 0,
            expected_lines: vec![expired.to_owned()],
        },
        LateRenewalTestCase {
            description: "SQLite, another holder took the lapsed lease",
            backend: Backend::Sqlite,
            takeovers: 1,
            expected_lines: vec![taken_over.to_owned()],
        },
        LateRenewalTestCase {
            description: "PostgreSQL, another holder took the lapsed lease",
            backend: Backend::Postgres,
            takeovers: 1,
            expected_lines: vec![taken_over.to_owned()],
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let acquired: DateTime<Utc> =
                DateTime::from_timestamp_millis(Utc::now().timestamp_millis())
                    .expect("a whole-millisecond start");
            let (renewed, logged) = with_database_clock(acquired, async {
                let lease = acquire_lease(store, (Uuid::now_v7(), None))
                    .await
                    .expect("acquire")
                    .expect("the only contender leads");
                set_database_clock(acquired + TimeDelta::seconds(42));
                for _ in 0..test_case.takeovers {
                    acquire_lease(store, (Uuid::now_v7(), None))
                        .await
                        .expect("take over")
                        .expect("the lapsed lease is free");
                }
                with_server_log(renew_lease(store, &lease)).await
            })
            .await;
            let fences: Vec<String> = logged
                .into_iter()
                .filter(|line| line.starts_with("scheduler_fenced "))
                .collect();
            assert_eq!(
                (renewed.is_err(), fences),
                (true, test_case.expected_lines),
                "{}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

/// The lease row locked by a session of its own, so a PostgreSQL renewal waits for it; SQLite renews in its writer turn, which the test's writer holds.
enum LeaseRowLock {
    Sqlite,
    Postgres(sqlx_core::transaction::Transaction<'static, sqlx_postgres::Postgres>),
}

impl LeaseRowLock {
    async fn take(store: &ControlStore) -> Self {
        match store {
            ControlStore::Sqlite(_) => Self::Sqlite,
            ControlStore::Postgres(pool) => {
                let mut transaction = pool.begin().await.expect("row lock session");
                sqlx_core::query::query(
                    "SELECT 1 FROM sqb_scheduler_lease WHERE name='scheduler' FOR UPDATE",
                )
                .execute(&mut *transaction)
                .await
                .expect("lock the lease row");
                Self::Postgres(transaction)
            }
        }
    }

    async fn release(self) {
        match self {
            Self::Sqlite => {}
            Self::Postgres(transaction) => transaction.rollback().await.expect("let the row go"),
        }
    }
}
