//! While one writer holds the writer lock, more writers than the pool has connections queue without taking one, so reads, and with them health, still get a connection.

use std::sync::{Arc, PoisonError};
use std::time::Duration;

use crate::health::_helpers::details::health_details_holding;
use crate::health::main::within_request::within_request;
use crate::health::models::{RequestTimings, ServerHealth};
use crate::store::constants::WRITER_LOCK_KEYS;
use crate::store::main::begin::begin;
use crate::store::main::commit::commit;
use crate::store::main::migrate_store::migrate_store;
use crate::store::models::{ControlStore, TransactionMode};
use crate::store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::store::tests::store_test_types::Backend;
use crate::store::tests::writer_queue::test_types::{
    WriterHolderTestCase, WriterQueueTestCase, WriterWaitingForLockTestCase,
};

#[test]
fn given_a_writer_holding_the_lock_when_more_writers_than_connections_wait_then_a_read_still_gets_a_connection()
 {
    let test_cases = [
        WriterQueueTestCase {
            description: "SQLite writers queue in the process",
            backend: Backend::Sqlite,
            waiting_writers: 15,
            expected_outcome: (true, true),
        },
        WriterQueueTestCase {
            description: "PostgreSQL writers queue before taking a connection",
            backend: Backend::Postgres,
            waiting_writers: 15,
            expected_outcome: (true, true),
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let holder = begin(store, TransactionMode::Write)
                .await
                .expect("the first writer takes the lock");
            let writers: Vec<tokio::task::JoinHandle<bool>> = (0..test_case.waiting_writers)
                .map(|_| {
                    let store = store.clone();
                    tokio::spawn(async move {
                        let transaction = begin(&store, TransactionMode::Write)
                            .await
                            .expect("a waiting writer gets its turn");
                        commit(transaction).await.is_ok()
                    })
                })
                .collect();
            // Every writer is waiting for the lock before the read asks for a connection.
            tokio::time::sleep(Duration::from_millis(500)).await;
            let read =
                tokio::time::timeout(Duration::from_secs(5), begin(store, TransactionMode::Read))
                    .await;
            let read_served = matches!(read, Ok(Ok(_)));
            drop(read);
            commit(holder).await.expect("the first writer commits");
            let mut writers_committed = true;
            for writer in writers {
                writers_committed &= tokio::time::timeout(Duration::from_secs(30), writer)
                    .await
                    .is_ok_and(|joined| joined.unwrap_or(false));
            }
            assert_eq!(
                (read_served, writers_committed),
                test_case.expected_outcome,
                "{}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_writer_serving_a_route_when_it_holds_the_lock_then_the_server_names_that_route_as_the_holder()
 {
    let route = "/api/locations/{location_id}/targets/{target}/metadata";
    let expected_detail = Some(format!("{route} has held the writer lock for 6 s"));
    let test_cases = [
        WriterHolderTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            route,
            expected_outcome: (Some(route.to_owned()), expected_detail.clone(), None, false),
        },
        WriterHolderTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            route,
            expected_outcome: (Some(route.to_owned()), expected_detail.clone(), None, false),
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let timings: Arc<RequestTimings> = Arc::new(RequestTimings::default());
            *timings.route.lock().unwrap_or_else(PoisonError::into_inner) =
                Some(test_case.route.to_owned());
            let holder = within_request(timings, begin(store, TransactionMode::Write))
                .await
                .expect("the writer takes the lock");
            let held: Option<(String, Duration)> = store.writer_holder().expect("holder");
            let health = ServerHealth::new("1.0.0", false);
            let detail = |held_for: u64| {
                health_details_holding(
                    &health,
                    held.clone()
                        .map(|(operation, _)| (operation, Duration::from_secs(held_for))),
                )
                .components[0]
                    .writer_hold
                    .clone()
            };
            let (long, short) = (detail(6), detail(1));
            commit(holder).await.expect("the writer commits");
            assert_eq!(
                (
                    held.map(|(operation, _)| operation),
                    long,
                    short,
                    store.writer_holder().expect("holder").is_some(),
                ),
                test_case.expected_outcome,
                "{}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_another_process_holding_the_database_lock_when_a_writer_waits_for_it_then_the_writer_is_not_reported_holding_it()
 {
    let test_cases = [
        WriterWaitingForLockTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_outcome: (false, true),
        },
        WriterWaitingForLockTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_outcome: (false, true),
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let other_process = OtherProcessLock::take(store).await;
            let writer = {
                let store = store.clone();
                tokio::spawn(async move { begin(&store, TransactionMode::Write).await })
            };
            // The writer has its turn and waits inside the database for the other process's lock.
            tokio::time::sleep(Duration::from_millis(500)).await;
            let reported_while_waiting = store.writer_holder().expect("holder").is_some();
            other_process.release().await;
            let transaction = tokio::time::timeout(Duration::from_secs(30), writer)
                .await
                .expect("the writer takes the lock")
                .expect("the writer task")
                .expect("the writer begins");
            let reported_once_locked = store.writer_holder().expect("holder").is_some();
            commit(transaction).await.expect("the writer commits");
            assert_eq!(
                (reported_while_waiting, reported_once_locked),
                test_case.expected_outcome,
                "{}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

/// The store's writer lock held on a connection of its own, as another server process holds it.
enum OtherProcessLock {
    Sqlite(rusqlite::Connection),
    Postgres(sqlx_core::pool::PoolConnection<sqlx_postgres::Postgres>),
}

impl OtherProcessLock {
    async fn take(store: &ControlStore) -> Self {
        let (class, object) = WRITER_LOCK_KEYS;
        match store {
            ControlStore::Sqlite(sqlite) => {
                let connection = rusqlite::Connection::open(&sqlite.path).expect("open");
                connection
                    .execute_batch("BEGIN IMMEDIATE")
                    .expect("take the lock");
                Self::Sqlite(connection)
            }
            ControlStore::Postgres(pool) => {
                let mut connection = pool.acquire().await.expect("connection");
                sqlx_core::query::query(&format!("SELECT pg_advisory_lock({class}, {object})"))
                    .execute(&mut *connection)
                    .await
                    .expect("take the lock");
                Self::Postgres(connection)
            }
        }
    }

    async fn release(self) {
        let (class, object) = WRITER_LOCK_KEYS;
        match self {
            Self::Sqlite(connection) => connection.execute_batch("COMMIT").expect("let go"),
            Self::Postgres(mut connection) => {
                sqlx_core::query::query(&format!("SELECT pg_advisory_unlock({class}, {object})"))
                    .execute(&mut *connection)
                    .await
                    .expect("let go");
            }
        }
    }
}
