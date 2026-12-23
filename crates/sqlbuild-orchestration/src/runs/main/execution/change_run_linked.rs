//! A lifecycle change whose run failure links under the address people reach the UI at.

use crate::run_core::runs::_helpers::lifecycle::change_run::change_run_in;
use crate::runs::models::RunChangeRequest;
use dagnet_server::runs::models::RunAuthority;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::write::write;
use dagnet_store::store::models::ControlStore;

/// A change whose run failure links under `origin`, the address people reach the UI at, as a worker's report through the API.
pub async fn change_run_linked(
    store: &ControlStore,
    (authority, request): (RunAuthority<'_>, &RunChangeRequest),
    origin: Option<&str>,
) -> Result<bool, ControlError> {
    write(store, |transaction| {
        change_run_in::<crate::runs::models::SqlRunHost>(transaction, (authority, request), origin)
    })
    .await
}
