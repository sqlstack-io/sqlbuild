//! Typed OIDC endpoints, and ID tokens that keep every claim for the configured groups claim.

use openidconnect::{EndpointMaybeSet, EndpointNotSet, EndpointSet};

pub type OidcClient = openidconnect::core::CoreClient<
    EndpointSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointMaybeSet,
    EndpointMaybeSet,
>;

pub type OidcIdToken = openidconnect::IdToken<
    crate::api::models::OidcExtraClaims,
    openidconnect::core::CoreGenderClaim,
    openidconnect::core::CoreJweContentEncryptionAlgorithm,
    openidconnect::core::CoreJwsSigningAlgorithm,
>;

/// Host redaction for refusal messages before they reach the server log.
pub type RedactText = fn(&str) -> String;
