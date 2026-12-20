//! Store fixtures retain their isolated SQLite directory or PostgreSQL database until cleanup.

use dagnet_store::store::models::ControlStore;

#[derive(Clone, Copy, Debug)]
pub(crate) enum Backend {
    Sqlite,
    Postgres,
}

#[derive(Debug)]
pub(crate) struct TestStore {
    pub(crate) store: ControlStore,
    pub(crate) directory: Option<tempfile::TempDir>,
    pub(crate) postgres: Option<(sqlx_postgres::PgPool, String)>,
    /// What `open_store` opened, so a second server can open its own handle on the same store.
    pub(crate) address: String,
}
