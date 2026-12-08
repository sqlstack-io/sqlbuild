//! Typed OIDC endpoints, and ID tokens that keep every claim for the configured groups claim.

use openidconnect::{EndpointMaybeSet, EndpointNotSet, EndpointSet};

pub(crate) type OidcClient = openidconnect::core::CoreClient<
    EndpointSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointMaybeSet,
    EndpointMaybeSet,
>;

pub(crate) type OidcIdToken = openidconnect::IdToken<
    crate::api::models::OidcExtraClaims,
    openidconnect::core::CoreGenderClaim,
    openidconnect::core::CoreJweContentEncryptionAlgorithm,
    openidconnect::core::CoreJwsSigningAlgorithm,
>;

/// A JSON parser over a gzip request body that stops past its decompressed-size bound.
pub(crate) type GzipJsonDeserializer<'body, 'reader> = serde_json::Deserializer<
    serde_json::de::IoRead<
        std::io::BufReader<
            &'reader mut crate::api::models::BoundedReader<
                flate2::read::MultiGzDecoder<&'body [u8]>,
            >,
        >,
    >,
>;
