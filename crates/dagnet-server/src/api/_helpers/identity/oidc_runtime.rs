use crate::api::_helpers::identity::oidc_provider::{
    https_url, invalid_provider, provider_transport, validate_group_roles,
};
use crate::api::main::transport::parse_origin_with::parse_origin_with;

use crate::api::models::{OidcAuthentication, OidcRuntime};
use dagnet_core::digest::main::sha256_hex::sha256_hex;
use dagnet_store::store::errors::ControlError;

impl TryFrom<OidcAuthentication> for OidcRuntime {
    type Error = ControlError;
    fn try_from(mut settings: OidcAuthentication) -> Result<Self, Self::Error> {
        settings.origin = parse_origin_with(&settings.origin, "OIDC", false)?;
        let issuer = https_url(&settings.issuer)?;
        if issuer.query().is_some() || issuer.fragment().is_some() {
            return Err(ControlError::Invalid(
                "OIDC issuer cannot contain a query or fragment".into(),
            ));
        }
        if settings.client_id.trim().is_empty() || settings.identities.keys().any(String::is_empty)
        {
            return Err(ControlError::Invalid(
                "OIDC requires a nonempty client ID and nonempty bound subjects".into(),
            ));
        }
        validate_group_roles(&settings)?;
        let (client_secret, http) = provider_transport(&settings)?;
        let configuration_id =
            sha256_hex(&serde_json::to_vec(&settings).map_err(|_| invalid_provider())?);
        Ok(OidcRuntime {
            settings,
            client_secret,
            http: http.build().map_err(|_| invalid_provider())?,
            configuration_id,
        })
    }
}
