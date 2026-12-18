//! A shorter wait for the control database's answer, and a store whose database stops answering.

use crate::api::tests::changes_helpers::silencing_proxy;
use crate::api::tests::test_types::SilencingProxy;
use crate::control_store::tests::store_helpers::open_test_store;
use crate::control_store::tests::store_test_types::{Backend, TestStore};
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_store::store::models::ControlStore;

/// A migrated PostgreSQL store, and a store on the same database through a proxy that goes silent, without closing, once told to; `None` without PostgreSQL.
pub(crate) async fn silenceable_store() -> Option<(TestStore, ControlStore, SilencingProxy)> {
    let fixture = open_test_store(Backend::Postgres).await?;
    migrate_store(&fixture.store).await.expect("migrate");
    let proxy = silencing_proxy(&fixture.store).await;
    let silenceable = ControlStore::Postgres(dagnet_store::store::models::PostgresStore {
        pool: proxy.pool.clone(),
        host: crate::control_store::constants::SQLBUILD_STORE_HOST,
    });
    Some((fixture, silenceable, proxy))
}
