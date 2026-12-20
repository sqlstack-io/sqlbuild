//! A login role on the test database whose password a test can rotate.

use sqlx_core::connection::Connection as _;
use uuid::Uuid;

use futures_util::future::OptionFuture;

use crate::control_store::tests::store_test_types::TestStore;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, ControlTransaction, TransactionMode};

/// A role that can log in to `fixture`'s PostgreSQL database with password `first`, and the URL for it with any password; no URL when the server lets a wrong password in, so a rotation can't be seen.
pub(super) async fn password_checked_role(fixture: &TestStore) -> (String, Option<reqwest::Url>) {
    let ControlStore::Postgres(dagnet_store::store::models::PostgresStore { pool: admin, .. }) =
        &fixture.store
    else {
        panic!("PostgreSQL fixture")
    };
    let role = format!("sqb_rotation_{}", Uuid::now_v7().simple());
    sqlx_core::query::query(&format!("CREATE ROLE {role} LOGIN PASSWORD 'first'"))
        .execute(admin)
        .await
        .expect("create a login role");
    let mut url = reqwest::Url::parse(&fixture.address).expect("test store URL");
    url.set_username(&role).expect("role in URL");
    url.set_password(Some("wrong")).expect("password in URL");
    let checked = sqlx_postgres::PgConnection::connect(url.as_str())
        .await
        .is_err();
    (role, checked.then_some(url))
}

/// `url` with `password`.
pub(super) fn with_password(url: &reqwest::Url, password: &str) -> String {
    let mut url = url.clone();
    url.set_password(Some(password)).expect("password in URL");
    url.into()
}

/// Run `statement` as the test database's owner.
pub(super) async fn administer(store: &ControlStore, statement: &str) {
    let ControlStore::Postgres(dagnet_store::store::models::PostgresStore { pool: admin, .. }) =
        store
    else {
        panic!("PostgreSQL fixture")
    };
    sqlx_core::query::query(statement)
        .execute(admin)
        .await
        .expect("administer the test database");
}

/// End `role`'s sessions and drop it.
pub(super) async fn drop_role(store: &ControlStore, role: &str) {
    administer(
        store,
        &format!("SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE usename='{role}'"),
    )
    .await;
    administer(store, &format!("DROP ROLE IF EXISTS {role}")).await;
}

/// Whether a read in `transaction` runs and commits.
pub(super) async fn finishes(transaction: ControlTransaction) -> bool {
    let read = query(transaction, "SELECT 1 AS one", Vec::new()).await;
    OptionFuture::from(read.ok().map(|(transaction, _)| commit(transaction)))
        .await
        .is_some_and(|committed| committed.is_ok())
}

/// Whether a read begun on `store` now runs and commits.
pub(super) async fn reads(store: &ControlStore) -> bool {
    let begun = begin(store, TransactionMode::Read).await;
    OptionFuture::from(begun.ok().map(finishes))
        .await
        .unwrap_or(false)
}
