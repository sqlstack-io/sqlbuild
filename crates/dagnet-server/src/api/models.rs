use axum::http::HeaderName;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::collections::{BTreeMap, BTreeSet};
use std::net::IpAddr;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Instant;
use uuid::Uuid;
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
/// A proxy names each signed-in person in a header that only `trusted_peers` may supply.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrustedProxyAuthentication {
    pub origin: String,
    /// The proxy's addresses; both loopback addresses when unset, for a proxy on the same host.
    #[serde(default = "crate::api::_helpers::proxy_settings::default_trusted_peers")]
    pub trusted_peers: std::collections::BTreeSet<std::net::IpAddr>,
    /// Host names a Host-preserving proxy sends, beyond loopback names and the origin's host.
    #[serde(default)]
    pub allowed_hosts: Vec<String>,
    /// Usernames pre-bound to existing principals; a binding wins over provisioning.
    #[serde(default)]
    pub identities: std::collections::BTreeMap<String, uuid::Uuid>,
    /// The header naming the signed-in person. The host supplies the default.
    #[serde(default)]
    pub username_header: Option<String>,
    /// A header carrying the person's display name, shown in the UI and never stored.
    #[serde(default)]
    pub display_name_header: Option<String>,
    /// A header carrying the person's email address, shown in the UI and never stored.
    #[serde(default)]
    pub email_header: Option<String>,
    #[serde(default)]
    pub unknown_users: UnknownProxyUsers,
    /// Where the UI's sign-out link goes, since only the proxy can end its own sign-in.
    #[serde(default)]
    pub proxy_logout_url: Option<String>,
}

/// What happens to a proxy username that is neither bound nor provisioned yet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnknownProxyUsers {
    /// Create the person with the installation-wide viewer role; admins grant more in the UI.
    #[default]
    ProvisionViewer,
    /// Refuse the request.
    Reject,
}

/// Who the proxy says this request's person is, beyond the username; read per request, never stored.
#[derive(Clone, Debug, Default)]
pub struct ProxyProfile {
    pub display_name: Option<String>,
    pub email: Option<String>,
}

#[derive(Debug)]
pub struct ProxySettings {
    pub trusted_peers: BTreeSet<IpAddr>,
    /// Lowercase host names a trusted peer's `Host` may carry, with any port.
    pub(crate) allowed_hosts: BTreeSet<String>,
    /// Canonical usernames bound to existing principals.
    pub identities: BTreeMap<String, Uuid>,
    pub username_header: HeaderName,
    pub(crate) display_name_header: Option<HeaderName>,
    pub(crate) email_header: Option<HeaderName>,
    pub provision: bool,
    pub logout_url: Option<String>,
    /// Untrusted peers already logged for sending the username header.
    pub(crate) noted_sources: Mutex<BTreeSet<IpAddr>>,
    /// Usernames already logged for naming another principal.
    pub(crate) noted_usernames: Mutex<BTreeSet<String>>,
    /// Refused `Host` values already logged.
    pub(crate) noted_hosts: Mutex<BTreeSet<String>>,
}
/// Installation-owned ambient access; never permits an administrative or execution default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DefaultRole {
    #[default]
    None,
    Viewer,
    /// A request without credentials that `[server.anonymous_run_reads]` let through: view, and view.evidence when `evidence`. Only the server's configuration grants it.
    #[serde(skip)]
    AnonymousRunReader {
        evidence: bool,
    },
}
/// When each service key's refusal was last audited, kept per router so the throttle stays local.
#[derive(Clone, Debug, Default)]
pub(crate) struct KeyRefusals(pub(crate) Arc<Mutex<HashMap<uuid::Uuid, Instant>>>);
/// Host-owned names on the wire, shared by sign-in, session validation and responses.
#[derive(Clone, Copy, Debug)]
pub struct BrowserNames {
    pub session_cookie: &'static str,
    pub csrf_cookie: &'static str,
    pub csrf_header: &'static str,
    pub key_prefix: &'static str,
}
#[derive(Clone, Debug)]
pub struct BrowserOrigin(pub String);
#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CliLoginStartRequest {
    pub(crate) client_hash: String,
}

#[derive(Clone, Copy, Debug)]
pub enum BrowserLoginMethod {
    Password,
    Oidc,
    Proxy,
}

#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CliLoginApprovalRequest {
    pub(crate) browser_code: String,
    pub(crate) approve: bool,
}

#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CliLoginClaimRequest {
    pub(crate) flow_id: uuid::Uuid,
    pub(crate) client_secret: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct CliLoginSessionResponse {
    pub(crate) identity: dagnet_auth::credentials::models::SessionIdentity,
    pub(crate) bearer: String,
}

impl std::fmt::Debug for CliLoginApprovalRequest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("CliLoginApprovalRequest")
            .field("approve", &self.approve)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for CliLoginClaimRequest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("CliLoginClaimRequest")
            .field("flow_id", &self.flow_id)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for CliLoginSessionResponse {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("CliLoginSessionResponse")
            .field("identity", &self.identity)
            .finish_non_exhaustive()
    }
}

/// Static host names used by the CLI approval page and its browser script.
#[derive(Clone, Copy, Debug)]
pub struct LoginPage {
    pub product: &'static str,
    pub command: &'static str,
    pub browser: BrowserNames,
    pub return_cookie: &'static str,
}

#[derive(Debug, utoipa::OpenApi)]
#[openapi(paths(
    crate::api::_helpers::cli_login::start,
    crate::api::_helpers::cli_login::approve,
    crate::api::_helpers::cli_login::claim
))]
pub struct LoginContract;
