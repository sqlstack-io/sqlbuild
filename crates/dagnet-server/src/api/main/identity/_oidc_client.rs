use crate::api::_helpers::identity::oidc_provider::{
    https_url, invalid_provider, request_provider,
};
use crate::api::models::OidcRuntime;
use crate::api::types::OidcClient;
use dagnet_store::store::errors::ControlError;
use openidconnect::core::{CoreClient, CoreProviderMetadata};
use openidconnect::{ClientId, IssuerUrl, RedirectUrl};
pub(in crate::api) async fn oidc_client(runtime: &OidcRuntime) -> Result<OidcClient, ControlError> {
    let http = |request| request_provider(runtime.http.clone(), request);
    let metadata = CoreProviderMetadata::discover_async(
        IssuerUrl::new(runtime.settings.issuer.clone()).map_err(|_| invalid_provider())?,
        &http,
    )
    .await
    .map_err(|_| invalid_provider())?;
    https_url(metadata.authorization_endpoint().as_str())?;
    https_url(
        metadata
            .token_endpoint()
            .ok_or_else(invalid_provider)?
            .as_str(),
    )?;
    Ok(CoreClient::from_provider_metadata(
        metadata,
        ClientId::new(runtime.settings.client_id.clone()),
        runtime.client_secret.clone(),
    )
    .set_redirect_uri(
        RedirectUrl::new(format!(
            "{}/api/auth/oidc/callback",
            runtime.settings.origin
        ))
        .map_err(|_| invalid_provider())?,
    ))
}
