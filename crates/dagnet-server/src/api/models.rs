use axum::http::HeaderName;
use dagnet_auth::credentials::models::AuthenticatedPerson;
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
    #[serde(default = "crate::api::_helpers::identity::proxy_settings::default_trusted_peers")]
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
    pub flow_cookie: &'static str,
    pub username_header: &'static str,
    pub principal_prefix: &'static [u8],
}

#[derive(Debug, utoipa::OpenApi)]
#[openapi(paths(
    crate::api::main::identity::_keys_only_mode::keys_only_mode,
    crate::api::_helpers::browser::password_sessions::login,
    crate::api::_helpers::browser::password_sessions::current,
    crate::api::_helpers::browser::password_sessions::logout,
    crate::api::_helpers::browser::password_sessions::change_password,
    crate::api::_helpers::browser::password_sessions::create_person,
    crate::api::_helpers::identity::oidc::login,
    crate::api::_helpers::identity::oidc::callback,
    crate::api::_helpers::browser::cli_login::start,
    crate::api::_helpers::browser::cli_login::approve,
    crate::api::_helpers::browser::cli_login::claim
))]
pub struct LoginContract;
#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct PasswordLoginRequest {
    pub(crate) username: String,
    pub(crate) password: String,
}

impl std::fmt::Debug for PasswordLoginRequest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PasswordLoginRequest")
            .field("username", &self.username)
            .finish_non_exhaustive()
    }
}

#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct PasswordChangeRequest {
    pub(crate) current_password: String,
    pub(crate) new_password: String,
}

impl std::fmt::Debug for PasswordChangeRequest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PasswordChangeRequest")
            .finish_non_exhaustive()
    }
}

/// A person to add who signs in with a password: their sign-in name, first password and built-in role everywhere, if any.
#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct PasswordPersonRequest {
    pub(crate) name: String,
    pub(crate) password: String,
    #[serde(default)]
    pub(crate) role: Option<dagnet_auth::access::models::BuiltinRole>,
}

impl std::fmt::Debug for PasswordPersonRequest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PasswordPersonRequest")
            .field("name", &self.name)
            .field("role", &self.role)
            .finish_non_exhaustive()
    }
}

/// The person just added.
#[derive(Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct PersonCreated {
    pub principal_id: uuid::Uuid,
}

#[derive(Serialize, Deserialize, utoipa::ToSchema)]
pub struct PasswordSessionResponse {
    pub identity: dagnet_auth::credentials::models::SessionIdentity,
    pub csrf_token: String,
}

impl std::fmt::Debug for PasswordSessionResponse {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PasswordSessionResponse")
            .field("identity", &self.identity)
            .finish_non_exhaustive()
    }
}
#[derive(Debug, Deserialize)]
pub(crate) struct OidcCallback {
    pub(crate) state: Option<openidconnect::CsrfToken>,
    pub(crate) code: Option<openidconnect::AuthorizationCode>,
}

#[derive(Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ExternalIdentityResponse {
    pub principal_id: uuid::Uuid,
    pub session_id: uuid::Uuid,
    pub expires_at: chrono::DateTime<chrono::Utc>,
    pub csrf_token: String,
}

impl std::fmt::Debug for ExternalIdentityResponse {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ExternalIdentityResponse")
            .field("principal_id", &self.principal_id)
            .field("session_id", &self.session_id)
            .field("expires_at", &self.expires_at)
            .finish_non_exhaustive()
    }
}
impl ServerContract {
    pub fn for_host(header: &str, login_command: &str) -> utoipa::openapi::OpenApi {
        use utoipa::OpenApi;
        let mut login = Self::openapi();
        login.merge(LoginContract::openapi());
        for path in login.paths.paths.values_mut() {
            if let Some(operation) = path.get.as_mut()
                && operation.operation_id.as_deref() == Some("readLoginMode")
                && let Some(description) = operation.description.as_mut()
            {
                *description = description.replace("the command line", login_command);
            }
            for parameter in path
                .post
                .iter_mut()
                .flat_map(|operation| operation.parameters.iter_mut().flatten())
            {
                if parameter.name == crate::api::constants::CSRF_HEADER {
                    parameter.name = header.to_owned();
                }
            }
        }
        login
    }
}
/// The proxy's sign-out URL, shown to people signed in through it.
#[derive(Clone, Debug)]
pub struct ProxyLogoutUrl(pub String);
/// How people sign in to this server.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LoginMode {
    Password,
    TrustedProxy,
    Oidc,
    /// Development on loopback: no sign-in, every request acts as the local development person.
    Disabled,
    /// No sign-in for people: only service account keys call the server.
    Keys,
}

/// How a server without a session is signed in to, answered before sign-in only where people can't.
#[derive(Clone, Copy, Debug, Serialize, utoipa::ToSchema)]
pub struct LoginModeAnswer {
    pub login_mode: LoginMode,
}

/// Explicit local development scope; never enabled by ordinary server startup.
#[derive(Clone, Debug)]
pub struct DevelopmentScope {
    pub location_id: uuid::Uuid,
    pub target: String,
    pub triggers: bool,
    /// The local person every accepted request acts as.
    pub principal_id: uuid::Uuid,
    /// Names taken in `Host` and `Origin` besides the local ones, each `name` or `name:port`.
    pub allowed_hosts: Vec<String>,
    /// An explicit opt-in to serve without sign-in beyond loopback.
    pub listens_beyond_loopback: bool,
}

/// The one way people sign in to this server, if any.
#[derive(Debug, Default)]
pub enum HumanLogin {
    #[default]
    None,
    Development(DevelopmentScope),
    Password(String),
    TrustedProxy(TrustedProxyAuthentication),
    Oidc(OidcAuthentication),
}

impl HumanLogin {
    /// The address people reach the server at, when a sign-in method names it.
    #[must_use]
    pub fn origin(&self) -> Option<&str> {
        match self {
            Self::Password(origin) => Some(origin),
            Self::TrustedProxy(proxy) => Some(&proxy.origin),
            Self::Oidc(oidc) => Some(&oidc.origin),
            Self::None | Self::Development(_) => None,
        }
    }
}

#[derive(Debug, Default)]
pub struct ApiAuthentication {
    pub login: HumanLogin,
    pub default_role: DefaultRole,
}

/// A request without credentials that the server's anonymous republish setting let through to a republish route.
#[derive(Clone, Copy, Debug)]
pub struct AnonymousRepublisher;

/// Which locations republish without credentials: `[server] allow_anonymous_republish`, unless the location's own entry in `[server.anonymous_republish_locations]` says otherwise. Only the server's configuration sets either.
#[derive(Clone, Debug, Default)]
pub struct AnonymousRepublish {
    pub allowed: bool,
    pub locations: std::collections::BTreeMap<Uuid, bool>,
}

impl AnonymousRepublish {
    /// Whether `location_id` takes republish requests, and their status and discovered-set reads, without credentials.
    #[must_use]
    pub fn allows(&self, location_id: Uuid) -> bool {
        self.locations
            .get(&location_id)
            .copied()
            .unwrap_or(self.allowed)
    }
}

/// Whether run lists, a run's details and its logs take requests without credentials, and whether those reads include output and error text: `[server.anonymous_run_reads]`, off unless the server's configuration turns it on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AnonymousRunReads {
    pub enabled: bool,
    pub evidence: bool,
}
impl DevelopmentScope {
    pub(crate) fn check_listener(
        &self,
        address: std::net::SocketAddr,
    ) -> Result<(), dagnet_store::store::errors::ControlError> {
        if !address.ip().is_loopback() && !self.listens_beyond_loopback {
            return Err(dagnet_store::store::errors::ControlError::Invalid(
                "disabled authentication requires a loopback listener".into(),
            ));
        }
        Ok(())
    }
}
#[derive(Debug, utoipa::OpenApi)]
#[openapi(paths(
    crate::api::_helpers::transport::output::run_output_index,
    crate::api::_helpers::transport::output::run_output_lines,
    crate::api::_helpers::transport::output::run_output_search,
    crate::api::_helpers::transport::output::run_output_matches,
    crate::api::_helpers::transport::output::run_output_download,
    crate::api::_helpers::transport::events::platform_events,
    crate::api::_helpers::transport::republish::request,
    crate::api::_helpers::transport::republish::read,
    crate::api::_helpers::transport::server_health::livez,
    crate::api::_helpers::transport::server_health::health,
    crate::api::_helpers::transport::trigger_history::ticks,
    crate::api::_helpers::transport::trigger_history::target_ticks,
    crate::api::_helpers::transport::trigger_history::trigger_changes,
    crate::api::_helpers::transport::trigger_writes::change_trigger,
    crate::api::_helpers::transport::trigger_writes::change_triggers,
    crate::api::_helpers::transport::audit::read,
    crate::api::_helpers::transport::acknowledgements::acknowledge,
    crate::api::_helpers::transport::acknowledgements::acknowledgements,
    crate::api::_helpers::transport::acknowledgements::acknowledge_attention,
    crate::api::_helpers::transport::acknowledgements::dismiss_skipped_event,
    crate::api::_helpers::transport::acknowledgements::attention_acknowledgements,
    crate::api::_helpers::transport::bootstrap::bootstrap,
    crate::api::_helpers::transport::settings::server,
    crate::api::_helpers::transport::changes::subscribe,
    crate::api::_helpers::transport::changes::subscribe_person,
    crate::api::_helpers::machine::output::output_batch,
    crate::api::_helpers::machine::work::progress,
    crate::api::_helpers::machine::trigger_reads::events,
    crate::api::_helpers::machine::trigger_reads::ticks,
    crate::api::_helpers::transport::server_health::details
))]
pub struct ServerContract;
/// The ID the request middleware gives each request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RequestId(pub uuid::Uuid);
#[derive(Clone, Copy, Debug)]
pub enum ReadResource {
    Run,
    Trigger,
}
/// The release a host names to its workers and locations.
#[derive(Clone, Copy, Debug)]
pub struct MachineRelease {
    pub product: &'static str,
    pub header: &'static str,
    pub version: fn() -> Option<&'static str>,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ReadAuditQuery {
    pub(crate) after: Option<i64>,
    pub(crate) before: Option<i64>,
    pub(crate) limit: Option<u32>,
}
/// Fixed-size routing payloads fit PostgreSQL NOTIFY even with long target labels.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub enum ChangeMessage<T> {
    Changed {
        location_id: uuid::Uuid,
        target_hash: String,
        topic: T,
    },
    CredentialsChanged,
    Resync,
}
/// One target's serialized `node_status` event data.
#[derive(Clone, Debug)]
pub struct NodeStatusUpdate {
    pub location_id: uuid::Uuid,
    pub target_hash: String,
    pub data: std::sync::Arc<str>,
}
/// Who reads a change stream, rechecked before every event; credentials are sensitive header values.
#[derive(Debug)]
pub enum ChangeSubscriber {
    /// The loopback development scope, which has no credential to recheck.
    Development,
    /// A location token.
    Location(axum::http::HeaderValue),
    /// A person, by browser or CLI session or by trusted proxy; sees no run IDs.
    Person {
        principal_id: uuid::Uuid,
        session: Option<axum::http::HeaderValue>,
        default_role: DefaultRole,
    },
}

/// Sensitive headers redact the bearer from Debug output and all wire notifications.
#[derive(Debug)]
pub(crate) struct ChangeStream<W: crate::api::types::ChangeWatch> {
    pub(crate) store: dagnet_store::store::models::ControlStore,
    pub(crate) subscriber: ChangeSubscriber,
    pub(crate) location_id: uuid::Uuid,
    pub(crate) target: String,
    pub(crate) target_hash: String,
    pub(crate) receiver: tokio::sync::broadcast::Receiver<ChangeMessage<W::Topic>>,
    pub(crate) updates: tokio::sync::broadcast::Receiver<NodeStatusUpdate>,
    /// Keeps the target's node states refreshed while the stream is open.
    pub(crate) _watch: W,
    pub(crate) stopped: tokio::sync::watch::Receiver<bool>,
    pub(crate) keepalive: tokio::time::Interval,
    pub(crate) initial: bool,
}
/// A serialized response and the entity tag naming its snapshot and state version.
#[derive(Clone, Debug)]
pub struct CachedJson {
    pub etag: Option<String>,
    pub body: axum::body::Bytes,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadQuery {
    pub limit: Option<u32>,
}
/// The server's version, storage, sign-in and retention, for administrators.
#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct ServerSettings {
    pub version: String,
    pub login_mode: LoginMode,
    /// Whether this server runs the scheduler; another server may hold the lease.
    pub scheduler: bool,
    pub installation: crate::health::models::InstallationRecord,
    pub retention: ServerRetention,
}

/// How long the server keeps each kind of record.
#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct ServerRetention {
    pub audit_days: i64,
    pub statistics_days: i64,
    /// Publications kept per location target.
    pub snapshots_kept: i64,
    /// Days a finished run keeps its log of events, statements and output.
    pub run_log_days: i64,
    /// Finished runs per location target that keep their logs.
    pub run_logs_kept: i64,
    /// Builds of each node, and results of each check, the store mirrors from the warehouse.
    pub state_history_versions: i64,
    pub platform_alert_days: i64,
    pub heartbeat_days: i64,
    pub location_health_days: i64,
    pub sensor_evaluation_days: i64,
}

/// Who asks for or reads a republish: the signed-in person, or no one on a request `AnonymousRepublisher` marks; any other request is refused before the handler runs.
#[derive(Clone, Copy, Debug)]
pub struct Republisher(pub Option<Uuid>);

impl<S: Send + Sync> axum::extract::FromRequestParts<S> for Republisher {
    type Rejection = axum::http::StatusCode;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        _: &S,
    ) -> Result<Self, Self::Rejection> {
        match (
            parts.extensions.get::<AuthenticatedPerson>(),
            parts.extensions.get::<AnonymousRepublisher>(),
        ) {
            (Some(AuthenticatedPerson(principal, _)), _) => Ok(Self(Some(*principal))),
            (None, Some(AnonymousRepublisher)) => Ok(Self(None)),
            (None, None) => Err(axum::http::StatusCode::UNAUTHORIZED),
        }
    }
}
/// What the UI needs first: how people sign in, and what this person may see and do.
#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct ControlBootstrap<T> {
    /// The running version of the host.
    pub version: String,
    pub login_mode: LoginMode,
    pub access: T,
    /// The display name a trusted proxy reported for this request, if it reports one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    /// The email address a trusted proxy reported for this request, if it reports one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    /// Where signing out goes when a trusted proxy owns the sign-in; absent means no sign-out link.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub logout_url: Option<String>,
    /// The signed-in person's own UI preferences.
    pub preferences: dagnet_control::preferences::models::PersonPreferences,
}
#[derive(Clone, Debug)]
pub struct ChangeFeed<T> {
    pub sender: tokio::sync::broadcast::Sender<ChangeMessage<T>>,
    pub stopped: tokio::sync::watch::Receiver<bool>,
    pub browser: BrowserNames,
}
/// SSE invalidation topics; `all` means refetch the authorized REST resources.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ChangeNotice<N> {
    pub topic: String,
    /// `node_status` only: the state version after this change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<u64>,
    /// `node_status` only: the version this change applies to; refetch node states when it is not yours.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_version: Option<u64>,
    /// `node_status` only: the nodes whose state changed, absent when `full` is set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub states: Option<std::collections::BTreeMap<String, N>>,
    /// `node_status` only: too many nodes changed, or the snapshot or changed build is new; refetch node states.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub full: Option<bool>,
}
/// How long a republish request or read waits for its result, in seconds.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RepublishWaitQuery {
    pub(crate) wait: Option<u64>,
}
/// A target's ticks scheduled at or after `since`, at most `limit`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TargetTicksQuery {
    pub(crate) since: chrono::DateTime<chrono::Utc>,
    pub(crate) limit: Option<u32>,
}
/// Each change of a trigger batch, in order: applied, or already made by an earlier request with the same event ID.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct TriggerBatchResponse {
    pub applied: Vec<bool>,
}

/// A trigger batch that changed nothing, because these sensors would turn on with missed events and neither a `resume` nor an `on_resume`.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct TriggerChoiceNeededBody {
    pub error: String,
    pub sensors: Vec<crate::scheduler::models::SensorChoiceNeeded>,
}

/// A page of platform events, newest first; `before` is the last storage ID of the previous page.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PlatformEventsQuery {
    pub(crate) before: Option<i64>,
    pub(crate) limit: Option<u32>,
}
