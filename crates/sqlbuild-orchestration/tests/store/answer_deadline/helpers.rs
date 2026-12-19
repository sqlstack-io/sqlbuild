//! A shorter wait for the control database's answer, and a store whose database stops answering.

use std::time::Duration;

use crate::api::tests::changes_helpers::silencing_proxy;
use crate::api::tests::test_types::SilencingProxy;
use crate::store::main::migrate_store::migrate_store;
use crate::store::models::ControlStore;
use crate::store::tests::store_helpers::open_test_store;
use crate::store::tests::store_test_types::{Backend, TestStore};

tokio::task_local! {
    static ANSWER_DEADLINE: Duration;
}

/// Every wait for the control database's answer inside `future` ends after `limit` instead of its own limit.
pub(crate) async fn with_answer_deadline<T>(limit: Duration, future: impl Future<Output = T>) -> T {
    ANSWER_DEADLINE.scope(limit, future).await
}

/// The wait a test set with `with_answer_deadline`, if any.
pub(crate) fn answer_deadline() -> Option<Duration> {
    ANSWER_DEADLINE.try_with(|limit| *limit).ok()
}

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
    let silenceable = ControlStore::Postgres(proxy.pool.clone());
    Some((fixture, silenceable, proxy))
}
