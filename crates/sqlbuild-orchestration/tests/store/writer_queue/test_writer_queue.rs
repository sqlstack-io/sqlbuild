//! While one writer holds the writer lock, more writers than the pool has connections queue without taking one, so reads, and with them health, still get a connection.

use std::time::Duration;

use crate::store::main::begin::begin;
use crate::store::main::commit::commit;
use crate::store::main::migrate_store::migrate_store;
use crate::store::models::TransactionMode;
use crate::store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::store::tests::store_test_types::Backend;
use crate::store::tests::writer_queue::test_types::WriterQueueTestCase;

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
