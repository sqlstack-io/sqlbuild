use crate::api::{
    _helpers::machine::release::{release_mismatch, release_refusal},
    models::MachineRelease,
};
use dagnet_api::api::errors::ApiError;
/// Refuse a snapshot its location's runtime compiled with a different release than this server's; a worker could not run it.
pub fn same_snapshot_release(host: MachineRelease, compiled_by: &str) -> Result<(), ApiError> {
    let server: Option<&str> = (host.version)();
    if server == Some(compiled_by) {
        return Ok(());
    }
    let client: Option<&str> = Some(compiled_by).filter(|version| !version.is_empty());
    Err(release_refusal(release_mismatch(
        host.product,
        "location's runtime",
        client,
        server.unwrap_or("unknown"),
    )))
}
