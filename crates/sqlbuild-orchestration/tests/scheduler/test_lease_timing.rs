//! A lease renewal kept waiting says what it waits on, and a lost lease says how late its renewal came.

use std::sync::{Arc, PoisonError};
use std::time::Duration;

use chrono::{DateTime, TimeDelta, Utc};
use uuid::Uuid;

use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::health::tests::helpers::with_server_log;
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::scheduler::tests::contracts::test_types::{LateRenewalTestCase, SlowRenewalTestCase};
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_control::scheduler::constants::SLOW_RENEWAL;
use dagnet_control::scheduler::main::renew_lease::renew_lease;
use dagnet_server::health::main::within_request::within_request;
use dagnet_server::health::models::RequestTimings;
use dagnet_store::store::models::ControlStore;
use dagnet_store::store::testing::{set_database_clock, with_database_clock};

/// The route the writer holding the lock serves.
const HOLDING_ROUTE: &str = "/api/runs/{run_id}/output/batches";

#[test]
fn given_a_renewal_kept_waiting_when_it_passes_the_warning_point_then_it_logs_what_it_waits_on() {
    let test_cases = [
        SlowRenewalTestCase {
            description: "SQLite renews in its writer turn",
            backend: Backend::Sqlite,
            expected_outcome: (
                true,
                1,
                vec![("writer turn".into(), HOLDING_ROUTE.into())],
                vec![SLOW_RENEWAL.as_millis() as u64],
            ),
        },
        SlowRenewalTestCase {
            description: "PostgreSQL renews on its lease session",
            backend: Backend::Postgres,
            expected_outcome: (
                true,
                1,
                vec![("lease session".into(), HOLDING_ROUTE.into())],
                vec![SLOW_RENEWAL.as_millis() as u64],
            ),
        },
    ];
    // Longer than the warning point, and short of the PostgreSQL lease session's statement limit.
    let held = Duration::from_millis(3500);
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
            let timings: Arc<RequestTimings> = Arc::new(RequestTimings::default());
            *timings
                .store
                .route
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = Some(HOLDING_ROUTE.to_owned());
            let writer =
                within_request(timings, dagnet_store::store::testing::writer_fault(store)).await;
            writer
                .turn()
                .expect("writer gate")
                .holder
                .locked
                .set(std::time::Instant::now())
                .expect("report the lock");
            let row = LeaseRowLock::take(store).await;
            let release = async {
                tokio::time::sleep(held).await;
                row.release().await;
                drop(writer);
            };
            let ((renewed, ()), logged) =
                with_server_log(async { tokio::join!(renew_lease(store, &lease), release) }).await;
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
                    waited,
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
            ControlStore::Postgres(dagnet_store::store::models::PostgresStore { pool, .. }) => {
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
