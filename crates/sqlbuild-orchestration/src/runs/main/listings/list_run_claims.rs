//! Recover ownership from active claims, not stale lifecycle events or elapsed heartbeat guesses.

use uuid::Uuid;

use crate::runs::models::RunClaim;
use dagnet_store::store::errors::ControlError;

use dagnet_store::store::models::ControlStore;

/// Keyset pages include claimed-but-unstarted work and never include a neighboring scope.
pub async fn list_run_claims(
    store: &ControlStore,
    scope: (Uuid, &str),
    after: Option<Uuid>,
) -> Result<Vec<RunClaim>, ControlError> {
    dagnet_server::runs::main::claims::list_run_claims::list_run_claims(store, scope, after).await
}
