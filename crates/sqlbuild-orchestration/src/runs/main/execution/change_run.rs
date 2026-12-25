//! Lifecycle changes share one transaction owner across trusted callers and person operations.

use crate::runs::models::RunChangeRequest;
use crate::runs::models::SqlRunHost;
use dagnet_server::runs::main::execution::change_run_linked::change_run_linked;
use dagnet_server::runs::models::RunAuthority;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// A change made under the scheduler lease links a failed run under the lease's origin; others link nothing.
pub async fn change_run(
    store: &ControlStore,
    authority: RunAuthority<'_>,
    request: &RunChangeRequest,
) -> Result<bool, ControlError> {
    change_run_linked::<SqlRunHost>(store, (authority, request), None).await
}
