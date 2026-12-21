use crate::api::constants::{HTTPS_SCHEME, OIDC_RESPONSE_BYTES};
use crate::api::models::OidcAuthentication;
use dagnet_api::tls::main::client_builder::client_builder;
use dagnet_auth::access::models::{BuiltinRole, RoleKey};
use dagnet_store::store::errors::ControlError;
use openidconnect::ClientSecret;
use std::time::Duration;
/// A claim that is not a list of nonempty strings, such as an overage pointer, gives no groups.
pub(crate) fn claim_groups(value: &serde_json::Value) -> Option<Vec<String>> {
    value.as_array()?.iter().map(group_name).collect()
}

fn group_name(value: &serde_json::Value) -> Option<String> {
    Some(value.as_str()?)
        .filter(|group| !group.is_empty())
        .map(str::to_owned)
}

pub(crate) fn validate_group_roles(settings: &OidcAuthentication) -> Result<(), ControlError> {
    if !settings.group_roles.is_empty()
        && settings.groups_claim.as_ref().is_none_or(String::is_empty)
    {
        return Err(ControlError::Invalid(
            "OIDC group roles require a nonempty groups_claim".into(),
        ));
    }
    for mapping in &settings.group_roles {
        let scoped = mapping.target.is_some() || matches!(mapping.role, RoleKey::Custom(_));
        let blank = |text: &str| text.trim().is_empty();
        if blank(&mapping.group)
            || mapping.role == RoleKey::Builtin(BuiltinRole::Admin)
            || matches!(&mapping.role, RoleKey::Custom(key) if blank(key))
            || mapping.target.as_deref().is_some_and(blank)
            || (scoped && mapping.location_id.is_none())
        {
            return Err(ControlError::Invalid(format!(
                "OIDC group {:?} needs a non-admin role, and a location for a target or custom role",
                mapping.group
            )));
        }
    }
    Ok(())
}

pub(crate) async fn request_provider(
    client: reqwest::Client,
    request: openidconnect::HttpRequest,
) -> Result<openidconnect::HttpResponse, ControlError> {
    if request.uri().scheme_str() != Some("https") {
        return Err(invalid_provider());
    }
    let mut response = client
        .execute(reqwest::Request::try_from(request).map_err(|_| invalid_provider())?)
        .await
        .map_err(|_| invalid_provider())?;
    let status = response.status();
    let headers = response.headers().clone();
    let mut bytes: Vec<u8> = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| invalid_provider())? {
        if chunk.len() > OIDC_RESPONSE_BYTES.saturating_sub(bytes.len()) {
            return Err(invalid_provider());
        }
        bytes.extend_from_slice(&chunk);
    }
    let mut result = openidconnect::HttpResponse::new(bytes);
    *result.status_mut() = status;
    *result.headers_mut() = headers;
    Ok(result)
}

pub(crate) fn https_url(value: &str) -> Result<reqwest::Url, ControlError> {
    let url = reqwest::Url::parse(value).map_err(|_| invalid_provider())?;
    if url.scheme() != HTTPS_SCHEME
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(ControlError::Invalid(
            "OIDC endpoints require HTTPS URLs without credentials".into(),
        ));
    }
    Ok(url)
}

pub(crate) fn invalid_provider() -> ControlError {
    ControlError::Invalid("OIDC identity-provider validation failed".into())
}
pub(crate) fn provider_transport(
    settings: &OidcAuthentication,
) -> Result<(Option<ClientSecret>, reqwest::ClientBuilder), ControlError> {
    let client_secret = settings
        .client_secret_env
        .as_ref()
        .map(|name| {
            let value = std::env::var(name).map_err(|_| {
                ControlError::Invalid(
                    "OIDC client-secret environment variable is unavailable".into(),
                )
            })?;
            if value.is_empty() {
                return Err(ControlError::Invalid(
                    "OIDC client secret must not be empty".into(),
                ));
            }
            Ok(ClientSecret::new(value))
        })
        .transpose()?;
    let mut http = client_builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(10));
    if let Some(path) = &settings.certificate_authority {
        let bytes = std::fs::read(path).map_err(|_| {
            ControlError::Invalid("could not read OIDC certificate authority".into())
        })?;
        let certificates = reqwest::Certificate::from_pem_bundle(&bytes)
            .map_err(|_| ControlError::Invalid("invalid OIDC PEM certificate authority".into()))?;
        if certificates.is_empty() {
            return Err(ControlError::Invalid(
                "OIDC certificate authority contains no certificates".into(),
            ));
        }
        for certificate in certificates {
            http = http.add_root_certificate(certificate);
        }
    }
    Ok((client_secret, http))
}
use crate::api::types::{OidcClient, OidcIdToken};
use openidconnect::{AccessTokenHash, OAuth2TokenResponse, TokenResponse};
pub(crate) fn verified_identity(
    client: &OidcClient,
    tokens: &openidconnect::core::CoreTokenResponse,
    (nonce, groups_claim): (&openidconnect::Nonce, Option<&str>),
) -> Result<(String, Vec<String>), ControlError> {
    let token: OidcIdToken = tokens
        .id_token()
        .ok_or_else(invalid_provider)?
        .to_string()
        .parse()
        .map_err(|_| invalid_provider())?;
    let verifier = client.id_token_verifier();
    let claims = token
        .claims(&verifier, nonce)
        .map_err(|_| invalid_provider())?;
    if let Some(expected) = claims.access_token_hash() {
        let actual = AccessTokenHash::from_token(
            tokens.access_token(),
            token.signing_alg().map_err(|_| invalid_provider())?,
            token
                .signing_key(&verifier)
                .map_err(|_| invalid_provider())?,
        )
        .map_err(|_| invalid_provider())?;
        if actual != *expected {
            return Err(invalid_provider());
        }
    }
    let groups = groups_claim
        .and_then(|claim| claims.additional_claims().0.get(claim))
        .and_then(claim_groups)
        .unwrap_or_default();
    Ok((claims.subject().as_str().to_owned(), groups))
}
