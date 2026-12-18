//! Open a control database without Python or warehouse connections.

use crate::changes::main::resolve_changes::resolve_changes;
use crate::store::_helpers::open_store_with::open_store_with;
use crate::store::errors::ControlError;
use crate::store::models::ControlStore;

/// Open PostgreSQL by URL, or SQLite by an explicit filesystem path, resolving changes as SQLBuild does; every pooled PostgreSQL session is held to the server's limits.
pub async fn open_store(url: &str) -> Result<ControlStore, ControlError> {
    open_store_with(url, resolve_changes).await
}
