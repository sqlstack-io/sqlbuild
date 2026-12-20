//! Closing a test store removes its PostgreSQL database while other sessions are still connected.

use crate::changes::constants::SQLBUILD_STORE_HOST;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::control_store::tests::teardown::helpers::databases_named;
use crate::control_store::tests::teardown::test_types::TeardownTestCase;
use dagnet_store::store::main::listen_changes::listen_changes;
use dagnet_store::store::models::ControlStore;

#[test]
fn given_a_session_still_connected_when_the_test_store_closes_then_its_database_is_removed() {
    let test_cases = [
        TeardownTestCase {
            description: "only the store's own pool",
            open_listeners: 0,
            expected_remaining: 0,
        },
        TeardownTestCase {
            description: "a change listener still connected, as a stopped API's relay leaves it",
            open_listeners: 1,
            expected_remaining: 0,
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(Backend::Postgres).await else {
                return;
            };
            let ControlStore::Postgres(dagnet_store::store::models::PostgresStore { pool, .. }) =
                &fixture.store
            else {
                unreachable!("a PostgreSQL fixture holds a PostgreSQL store");
            };
            let mut listeners = Vec::new();
            for _ in 0..test_case.open_listeners {
                listeners.push(
                    listen_changes((pool, SQLBUILD_STORE_HOST.prefix))
                        .await
                        .expect("listen for changes"),
                );
            }
            let database = fixture
                .postgres
                .as_ref()
                .expect("PostgreSQL fixture")
                .1
                .clone();
            close_test_store(fixture).await;
            drop(listeners);
            assert_eq!(
                databases_named(&database).await,
                test_case.expected_remaining,
                "{}",
                test_case.description
            );
        });
    }
}
