//! A lifecycle change whose run failure links under the address people reach the UI at.

use crate::runs::models::{RunChangeRequest, SqlRunHost};
use dagnet_server::runs::models::RunAuthority;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// A change whose run failure links under `origin`, the address people reach the UI at, as a worker's report through the API.
pub async fn change_run_linked(
    store: &ControlStore,
    change: (RunAuthority<'_>, &RunChangeRequest),
    origin: Option<&str>,
) -> Result<bool, ControlError> {
    crate::run_core::runs::main::execution::change_run_linked::change_run_linked::<SqlRunHost>(
        store, change, origin,
    )
    .await
}
