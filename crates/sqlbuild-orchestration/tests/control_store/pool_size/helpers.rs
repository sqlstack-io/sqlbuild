//! Pools a server opens on a disposable PostgreSQL database.

use crate::control_store::main::open_server_store::open_server_store;
use crate::control_store::models::ControlPool;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store};
use crate::control_store::tests::store_test_types::Backend;
use dagnet_store::store::models::ControlStore;

/// The connections the test database leaves clients that aren't superusers, and the size of a server pool opened there with each of `pools`, or the error that refused it.
pub(super) async fn opened_pools(
    pools: Vec<fn(u32) -> ControlPool>,
) -> Option<(u32, Vec<Result<u32, String>>)> {
    let fixture = open_test_store(Backend::Postgres).await?;
    let ControlStore::Postgres(dagnet_store::store::models::PostgresStore { pool, .. }) =
        &fixture.store
    else {
        unreachable!("a PostgreSQL fixture")
    };
    let (most, reserved): (i32, i32) = sqlx_core::query_as::query_as(
        "SELECT current_setting('max_connections')::int, \
         current_setting('superuser_reserved_connections')::int \
         + COALESCE(NULLIF(current_setting('reserved_connections', true), '')::int, 0)",
    )
    .fetch_one(pool)
    .await
    .expect("connection limits");
    let available: u32 = u32::try_from(most - reserved).expect("a positive limit");
    let mut outcomes: Vec<Result<u32, String>> = Vec::new();
    let mut stores: Vec<ControlStore> = Vec::new();
    for pool in pools {
        let opened: Result<ControlStore, String> =
            open_server_store(&fixture.address, pool(available))
                .await
                .map_err(|error| error.to_string());
        outcomes.push(opened.as_ref().map(pool_size).map_err(Clone::clone));
        stores.extend(opened);
    }
    for store in stores {
        let ControlStore::Postgres(dagnet_store::store::models::PostgresStore { pool, .. }) = store
        else {
            unreachable!("a PostgreSQL store")
        };
        pool.close().await;
    }
    close_test_store(fixture).await;
    Some((available, outcomes))
}

/// The connections `store`'s pool may open.
fn pool_size(store: &ControlStore) -> u32 {
    let ControlStore::Postgres(dagnet_store::store::models::PostgresStore { pool, .. }) = store
    else {
        unreachable!("a PostgreSQL store")
    };
    pool.options().get_max_connections()
}
