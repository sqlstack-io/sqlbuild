use crate::api::_helpers::identity::oidc_provider::{
    invalid_provider, request_provider, verified_identity,
};
use crate::api::main::identity::_oidc_client::oidc_client;
use crate::api::models::OidcRuntime;
use dagnet_auth::credentials::models::StoredOidcFlow;
use dagnet_store::store::errors::ControlError;
use openidconnect::AuthorizationCode;
/// Re-reads the signed ID token with every claim kept, so the configured groups claim survives.
pub(in crate::api) async fn verify_oidc_code(
    runtime: &OidcRuntime,
    code: AuthorizationCode,
    flow: StoredOidcFlow,
) -> Result<(String, Vec<String>), ControlError> {
    let client = oidc_client(runtime).await?;
    let http = |request| request_provider(runtime.http.clone(), request);
    let tokens = client
        .exchange_code(code)
        .map_err(|_| invalid_provider())?
        .set_pkce_verifier(flow.pkce_verifier)
        .request_async(&http)
        .await
        .map_err(|_| invalid_provider())?;
    verified_identity(
        &client,
        &tokens,
        (&flow.nonce, runtime.settings.groups_claim.as_deref()),
    )
}
