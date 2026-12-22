use crate::api::models::MachineRelease;
use axum::http::{HeaderMap, StatusCode};
use dagnet_api::api::{errors::ApiError, models::ApiErrorCode};
use dagnet_auth::credentials::models::{CredentialScope, TokenIdentity};
use std::borrow::Cow;
/// Refuse a location or worker that names a different release than this server's, or none, before it can poll, claim, publish or report; old and new releases never share work. A development session's own requests carry no bearer and are not checked: its location runs the server's own executable. The request-ID layer logs each refusal.
pub(crate) fn same_release(
    host: MachineRelease,
    headers: &HeaderMap,
    identity: &TokenIdentity,
) -> Result<(), String> {
    let server: Option<&str> = (host.version)();
    let client = client_release(headers, host);
    if client.as_deref() == server {
        return Ok(());
    }
    let who: &str = match identity.scope {
        CredentialScope::Location { .. } => "location",
        CredentialScope::Run { .. } => "worker",
    };
    Err(release_mismatch(
        host.product,
        who,
        client.as_deref(),
        server.unwrap_or("unknown"),
    ))
}
/// The release a location or worker named in its request, if it named one; a name that isn't UTF-8 is kept, lossily, as another release.
pub(crate) fn client_release(headers: &HeaderMap, host: MachineRelease) -> Option<Cow<'_, str>> {
    headers
        .get(host.header)
        .map(|value| String::from_utf8_lossy(value.as_bytes()))
}
pub(crate) fn release_refusal(message: String) -> ApiError {
    ApiError {
        status: StatusCode::CONFLICT,
        message,
        decision_id: None,
        code: Some(ApiErrorCode::ReleaseMismatch),
        field: None,
        cause: None,
    }
}
/// Why a `who` running release `client`, or a release too old to name one, may not work with a server running `server`.
pub(crate) fn release_mismatch(
    product: &str,
    who: &str,
    client: Option<&str>,
    server: &str,
) -> String {
    let client: String = client.map_or_else(
        || format!("an older {product} that doesn't name its version"),
        |client| format!("{product} {client}"),
    );
    format!(
        "this {who} runs {client} and the server runs {product} {server}; run the same {product} version on both"
    )
}
/// Refuse a snapshot its location's runtime compiled with a different release than this server's; a worker could not run it.
pub(crate) fn same_snapshot_release(
    host: MachineRelease,
    compiled_by: &str,
) -> Result<(), ApiError> {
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
