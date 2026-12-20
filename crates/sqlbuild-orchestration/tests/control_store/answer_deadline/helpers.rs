//! A shorter wait for the control database's answer, and a store whose database stops answering.

use std::time::Duration;

use crate::api::tests::changes_helpers::silencing_proxy;
use crate::api::tests::test_types::SilencingProxy;
use crate::control_store::tests::store_helpers::open_test_store;
use crate::control_store::tests::store_test_types::{Backend, TestStore};
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_store::store::models::ControlStore;
use dagnet_store::store::testing::with_answer_deadline;

/// The wait the store's setup gets, far longer than any setup statement takes, so a slow runner's migration is never held to the shorter wait a test checks.
const SETUP_ANSWER_DEADLINE: Duration = Duration::from_secs(60);

/// A migrated PostgreSQL store, and a store on the same database through a proxy that goes silent, without closing, once told to; `None` without PostgreSQL. Setup waits far longer than any setup statement takes, whatever wait the test set.
pub(crate) async fn silenceable_store() -> Option<(TestStore, ControlStore, SilencingProxy)> {
    let (fixture, proxy) = with_answer_deadline(SETUP_ANSWER_DEADLINE, async {
        let fixture = open_test_store(Backend::Postgres).await?;
        migrate_store(&fixture.store).await.expect("migrate");
        let proxy = silencing_proxy(&fixture.store).await;
        Some((fixture, proxy))
    })
    .await?;
    let silenceable = ControlStore::Postgres(dagnet_store::store::models::PostgresStore {
        pool: proxy.pool.clone(),
        host: crate::control_store::constants::SQLBUILD_STORE_HOST,
    });
    Some((fixture, silenceable, proxy))
}
