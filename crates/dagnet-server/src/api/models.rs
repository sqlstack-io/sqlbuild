use serde::{Deserialize, Serialize};
/// What a development request's `Host` and `Origin` may say, in lower case.
#[derive(Clone, Debug)]
pub struct DevelopmentAuthorities {
    pub hosts: Vec<String>,
    pub origins: Vec<String>,
}
/// One file of the built web UI, embedded at compile time and served at `path`.
#[derive(Debug)]
pub struct UiAsset {
    pub path: &'static str,
    pub body: &'static [u8],
}
/// Exact issuer/subject bindings authenticate existing people; beta group mappings grant roles.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OidcAuthentication {
    pub origin: String,
    pub issuer: String,
    pub client_id: String,
    pub client_secret_env: Option<String>,
    pub certificate_authority: Option<std::path::PathBuf>,
    pub identities: std::collections::BTreeMap<String, uuid::Uuid>,
    /// The ID-token claim that lists the person's groups; no claim means no groups.
    #[serde(default)]
    pub groups_claim: Option<String>,
    #[serde(default)]
    pub group_roles: Vec<GroupRole>,
}

/// The verified ID token's claims beyond the standard ones, read only for the groups claim.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OidcExtraClaims(pub(crate) serde_json::Map<String, serde_json::Value>);

impl openidconnect::AdditionalClaims for OidcExtraClaims {}

/// Members of an identity-provider group get a role, optionally in one location and target.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GroupRole {
    pub group: String,
    pub role: dagnet_auth::access::models::RoleKey,
    pub location_id: Option<uuid::Uuid>,
    pub target: Option<String>,
}

#[derive(Debug)]
pub struct OidcRuntime {
    pub settings: OidcAuthentication,
    pub(crate) client_secret: Option<openidconnect::ClientSecret>,
    pub(crate) http: reqwest::Client,
    pub configuration_id: String,
}
