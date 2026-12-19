//! Credentials identify a caller; principal permissions are a separate authorization decision.

use std::net::IpAddr;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::credentials::constants::DEFAULT_AUDIT_RETENTION_DAYS;
use crate::store::errors::ControlError;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum CredentialScope {
    Location { location_id: Uuid },
    Run { run_id: Uuid, claim_id: Uuid },
}

/// Server-derived request metadata, never copied from an action's JSON body.
#[derive(Clone, Debug)]
pub struct AuditContext {
    pub actor: String,
    pub granting_role: String,
    pub request_id: Uuid,
    pub ip_address: Option<IpAddr>,
}

/// Durable security facts with an exclusive storage-order cursor.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SecurityAuditEvent {
    pub storage_id: i64,
    pub event_id: Uuid,
    pub occurred_at: DateTime<Utc>,
    pub actor: String,
    pub action: String,
    pub granting_role: String,
    pub request_id: Uuid,
    pub ip_address: Option<String>,
    pub scope_json: serde_json::Value,
    pub before_json: serde_json::Value,
    pub after_json: serde_json::Value,
    /// The person's name when `actor` is a principal; person reads set it, exports leave it out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor_name: Option<String>,
    /// Whether `actor` is a person or a service account; set with `actor_name`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor_kind: Option<PrincipalKind>,
}

/// The server's newest refusal of a location that runs another SQLBuild release than the server.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ReleaseRefusal {
    pub refused_at: DateTime<Utc>,
    /// The refusal the location received, naming both releases.
    pub reason: String,
}

/// A principal signs in as a person, or calls with an API key as a service account.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PrincipalKind {
    Person,
    Service,
}

/// A person as administrators see them: how they sign in, their SSO groups and live sessions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct PersonSummary {
    pub principal_id: Uuid,
    pub name: String,
    pub created_at: DateTime<Utc>,
    pub disabled_at: Option<DateTime<Utc>>,
    pub has_password: bool,
    /// Groups the identity provider reported at the person's last SSO sign-in.
    pub groups: Vec<String>,
    /// Unrevoked, unexpired browser and CLI sessions; none while the person is disabled.
    pub active_sessions: i64,
    pub last_signed_in_at: Option<DateTime<Utc>>,
}

/// Who holds which role where: assigned to people here, or mapped to SSO groups in server config.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RoleHoldings {
    pub assignments: Vec<PersonRole>,
    pub group_roles: Vec<GroupRole>,
}

/// A role usable on one location target: built in, or published by the location's project.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RoleOverview {
    pub key: String,
    pub builtin: bool,
    /// The project's description; absent for built-in roles.
    pub description: Option<String>,
    /// Built-in roles: one grant without selectors, meaning every node. Custom roles: their published grants.
    pub grants: Vec<RoleOverviewGrant>,
    /// Active people holding the role here or everywhere, assigned directly or through an SSO group.
    pub holders: u64,
}

/// Node selectors, the actions they grant, and the nodes each selector matched when published.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RoleOverviewGrant {
    pub nodes: Vec<String>,
    pub permissions: Vec<Action>,
    pub matched: std::collections::BTreeMap<String, Vec<String>>,
}

/// A role assigned to one person, everywhere or on one location and target.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct PersonRole {
    pub assignment_id: Uuid,
    pub principal_id: Uuid,
    pub name: String,
    pub role_key: String,
    pub location_id: Option<Uuid>,
    pub target: Option<String>,
}

/// A role every member of an SSO group holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct GroupRole {
    pub group_name: String,
    pub role_key: String,
    pub location_id: Option<Uuid>,
    pub target: Option<String>,
}

/// Installation configuration: rows past the horizon stay until every sink and retry lookup is done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AuditRetention {
    days: u16,
}

impl AuditRetention {
    pub fn days(days: u16) -> Result<Self, ControlError> {
        if days == 0 {
            return Err(ControlError::Invalid(
                "audit retention must keep at least one day".into(),
            ));
        }
        Ok(Self { days })
    }

    pub(crate) fn cutoff(self, now: DateTime<Utc>) -> DateTime<Utc> {
        now - chrono::Duration::days(i64::from(self.days))
    }

    pub(crate) fn kept_days(self) -> u16 {
        self.days
    }
}

impl Default for AuditRetention {
    fn default() -> Self {
        Self {
            days: DEFAULT_AUDIT_RETENTION_DAYS,
        }
    }
}

/// Closed permission vocabulary; unknown actions fail deserialization.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, utoipa::ToSchema,
)]
pub enum Action {
    #[serde(rename = "view")]
    View,
    #[serde(rename = "view.sql")]
    ViewSql,
    #[serde(rename = "view.evidence")]
    ViewEvidence,
    #[serde(rename = "job.run")]
    JobRun,
    #[serde(rename = "run.cancel")]
    RunCancel,
    #[serde(rename = "run.rerun")]
    RunRerun,
    #[serde(rename = "run.rewrite_history")]
    RunRewriteHistory,
    #[serde(rename = "run.prioritise")]
    RunPrioritise,
    #[serde(rename = "run.warehouse")]
    RunWarehouse,
    #[serde(rename = "run.vars")]
    RunVars,
    #[serde(rename = "run.load")]
    RunLoad,
    #[serde(rename = "run.clone")]
    RunClone,
    #[serde(rename = "run.janitor")]
    RunJanitor,
    #[serde(rename = "trigger.toggle")]
    TriggerToggle,
    #[serde(rename = "sensor.reset_cursor")]
    SensorResetCursor,
    #[serde(rename = "run.adhoc")]
    RunAdhoc,
    #[serde(rename = "connection.test")]
    ConnectionTest,
    #[serde(rename = "location.republish")]
    LocationRepublish,
    /// Run a model's query read-only and read its first rows, which spends warehouse time.
    #[serde(rename = "data.preview")]
    DataPreview,
    #[serde(rename = "user.manage")]
    UserManage,
    #[serde(rename = "role.assign")]
    RoleAssign,
    #[serde(rename = "audit.view")]
    AuditView,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum BuiltinRole {
    Viewer,
    Operator,
    Developer,
    Admin,
}

/// A built-in role by name, or a custom role a location publishes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(untagged)]
pub enum RoleKey {
    Builtin(BuiltinRole),
    Custom(String),
}

impl From<BuiltinRole> for RoleKey {
    fn from(role: BuiltinRole) -> Self {
        Self::Builtin(role)
    }
}

/// One grant of a project role: node selectors, their permissions, and each selector's nodes.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoleGrant {
    pub nodes: std::collections::BTreeSet<String>,
    pub permissions: std::collections::BTreeSet<Action>,
    #[serde(default)]
    pub resolved_nodes: std::collections::BTreeMap<String, std::collections::BTreeSet<String>>,
}

/// One project role of a `roles.toml` file or a published `roles` document.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoleDefinition {
    pub description: String,
    pub grants: Vec<RoleGrant>,
}

/// The reviewed project-root `roles.toml` file.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RolesFile {
    #[serde(default)]
    pub(crate) roles: std::collections::BTreeMap<String, RoleDefinition>,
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

/// Scope is computed by the server from the operation, never accepted as a claimed write set.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct PermissionScope {
    pub(crate) action: Action,
    pub(crate) location_id: Option<Uuid>,
    pub(crate) target: Option<String>,
    pub(crate) nodes: std::collections::BTreeSet<String>,
}

impl PermissionScope {
    /// An action on every node, installation-wide or within one location target.
    pub(crate) fn action(action: Action, target: Option<(Uuid, &str)>) -> Self {
        Self {
            action,
            location_id: target.map(|(location_id, _)| location_id),
            target: target.map(|(_, target)| target.into()),
            nodes: Default::default(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RoleAssignmentRequest {
    pub principal_id: Uuid,
    pub role: RoleKey,
    pub location_id: Option<Uuid>,
    pub target: Option<String>,
    #[serde(default)]
    pub revoke: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenIdentity {
    pub token_id: Uuid,
    pub scope: CredentialScope,
    pub expires_at: DateTime<Utc>,
}

/// Proof of one password version, not authorization or an issued session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VerifiedPassword {
    pub principal_id: Uuid,
    pub credential_id: Uuid,
}

#[derive(Clone, Copy, Debug)]
pub enum PasswordAuthority {
    Operator(Uuid),
    Reauthenticated {
        proof: VerifiedPassword,
        session_id: Uuid,
    },
}

/// Administrator membership and person eligibility share the final-admin invariant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AdministratorChange {
    Grant,
    Revoke,
    Disable,
    Enable,
}

/// The person a request authenticated as, and their session unless a trusted proxy vouched.
#[derive(Clone, Copy, Debug)]
pub(crate) struct AuthenticatedPerson(pub(crate) Uuid, pub(crate) Option<Uuid>);

/// A request without credentials that the server's anonymous republish setting let through to a republish route.
#[derive(Clone, Copy, Debug)]
pub(crate) struct AnonymousRepublisher;

/// Who asks for or reads a republish: the signed-in person, or no one on a request `AnonymousRepublisher` marks; any other request is refused before the handler runs.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Republisher(pub(crate) Option<Uuid>);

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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SessionIdentity {
    pub session_id: Uuid,
    pub principal_id: Uuid,
    pub expires_at: DateTime<Utc>,
}

pub enum SessionAccess<'a> {
    Read,
    Write { csrf: &'a str },
}

pub struct IssuedSession {
    pub identity: SessionIdentity,
    pub bearer: String,
    pub csrf: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct StartedLogin {
    pub(crate) browser_code: String,
    pub(crate) expires_at: DateTime<Utc>,
}

#[derive(Debug)]
pub(crate) enum ClaimedLogin {
    Pending,
    Unavailable,
    Authenticated(IssuedSession),
}

#[derive(Debug, Deserialize)]
pub(crate) struct StoredLogin {
    pub(crate) client_hash: String,
    pub(crate) principal_id: Option<Uuid>,
    pub(crate) session_id: Option<Uuid>,
}

impl std::fmt::Debug for StartedLogin {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("StartedLogin")
            .field("expires_at", &self.expires_at)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for IssuedSession {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("IssuedSession")
            .field("identity", &self.identity)
            .field("bearer", &"[redacted]")
            .field("csrf", &"[redacted]")
            .finish()
    }
}

#[derive(Debug)]
pub enum PasswordLogin {
    Authenticated(IssuedSession),
    Denied { throttled: bool },
}

pub enum AuthenticationAttempt<'a> {
    Login(&'a str),
    Reauthenticate(Uuid),
    IdentityProvider,
}

#[derive(Debug)]
pub(crate) struct OidcFlowStart {
    pub(crate) state: openidconnect::CsrfToken,
    pub(crate) browser: openidconnect::CsrfToken,
    pub(crate) nonce: openidconnect::Nonce,
    pub(crate) pkce_verifier: openidconnect::PkceCodeVerifier,
}

#[derive(Debug, Deserialize)]
pub(crate) struct StoredOidcFlow {
    pub(crate) flow_id: Uuid,
    pub(crate) browser_hash: String,
    pub(crate) nonce: openidconnect::Nonce,
    pub(crate) pkce_verifier: openidconnect::PkceCodeVerifier,
}

#[derive(Debug, Deserialize)]
pub(crate) struct StoredSession {
    #[serde(flatten)]
    pub(crate) identity: SessionIdentity,
    pub(crate) secret_hash: String,
    pub(crate) csrf_hash: String,
}

/// The bearer is returned once. Debug output must never contain it.
#[derive(Serialize)]
pub struct IssuedToken {
    pub identity: TokenIdentity,
    pub bearer: String,
}

impl std::fmt::Debug for IssuedToken {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("IssuedToken")
            .field("identity", &self.identity)
            .field("bearer", &"[redacted]")
            .finish()
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct StoredToken {
    pub(crate) token_id: Uuid,
    pub(crate) scope_json: CredentialScope,
    pub(crate) secret_hash: String,
    pub(crate) expires_at: DateTime<Utc>,
}

/// How a service account key came to be: made by SQLBuild, or chosen with the CLI's `--key-from-env`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ServiceKeyOrigin {
    Issued,
    Imported,
}

impl ServiceKeyOrigin {
    /// The stored text, as the store's check constraint names it.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Issued => "issued",
            Self::Imported => "imported",
        }
    }
}

/// One working key of a service account; never the key itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ServiceKeySummary {
    pub key_id: Uuid,
    /// The non-secret start of the key, e.g. `sqbk_Q7m2xT`.
    pub prefix: String,
    pub origin: ServiceKeyOrigin,
    pub created_at: DateTime<Utc>,
    /// Who made it; none when the control-store owner did, with the CLI.
    pub created_by: Option<String>,
    /// The last request this key authenticated that wasn't refused.
    pub last_used_at: Option<DateTime<Utc>>,
    /// When a key replaced by a rotation stops working; none for the current key.
    pub expires_at: Option<DateTime<Utc>>,
}

/// A service account as administrators see it: its role, state and working keys.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ServiceAccountSummary {
    pub principal_id: Uuid,
    pub name: String,
    pub description: Option<String>,
    /// Its built-in role everywhere; none when it holds no installation-wide built-in role.
    pub role: Option<BuiltinRole>,
    pub created_at: DateTime<Utc>,
    pub created_by: Option<String>,
    /// While set, every key of the account is refused.
    pub disabled_at: Option<DateTime<Utc>>,
    /// The newest last use of any of its keys, stopped ones included.
    pub last_used_at: Option<DateTime<Utc>>,
    /// Keys that work, or will once the account is enabled: the current key first, then one still in its overlap.
    pub keys: Vec<ServiceKeySummary>,
}

/// A service account with a key that is returned only this once; the store keeps only its hash.
#[derive(Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct IssuedServiceKey {
    pub account: ServiceAccountSummary,
    pub key: String,
}

/// A service account to add: its name, what uses it, and its built-in role everywhere.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewServiceAccount {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    pub role: BuiltinRole,
}

/// A rotation: how many minutes the replaced key keeps working, at most a day; none or 0 stops it at once.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ServiceKeyRotation {
    #[serde(default)]
    pub overlap_minutes: Option<i64>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ServiceAccountState {
    pub disabled: bool,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ServiceAccountRole {
    pub role: BuiltinRole,
}

/// Who changes a service account: an authenticated person, whose permissions are checked, or the control-store owner.
#[derive(Clone, Copy, Debug)]
pub enum ServiceAccountAuthority {
    Owner,
    Person(Uuid),
}

/// The service account a request's key authenticated, and when that key was last recorded as used.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ServiceKeyIdentity {
    pub(crate) principal_id: Uuid,
    pub(crate) key_id: Uuid,
    pub(crate) last_used_at: Option<DateTime<Utc>>,
}

/// A stored key as authentication reads it, with whether its account is disabled.
#[derive(Debug, Deserialize)]
pub(crate) struct ServiceKeyState {
    pub(crate) key_id: Uuid,
    pub(crate) principal_id: Uuid,
    pub(crate) expires_at: Option<DateTime<Utc>>,
    pub(crate) revoked_at: Option<DateTime<Utc>>,
    pub(crate) last_used_at: Option<DateTime<Utc>>,
    pub(crate) disabled_at: Option<DateTime<Utc>>,
}

/// A key made for a service account, returned only once, and its non-secret prefix.
pub(crate) struct NewServiceKey {
    pub(crate) key: String,
    pub(crate) prefix: String,
    pub(crate) origin: ServiceKeyOrigin,
}

/// What a presented key turned out to be.
#[derive(Clone, Copy, Debug)]
pub(crate) enum ServiceKeyCheck {
    Accepted(ServiceKeyIdentity),
    /// A key the store knows, refused because its account is disabled or it was stopped or expired.
    Refused {
        principal_id: Uuid,
        key_id: Uuid,
        reason: &'static str,
    },
    Unknown,
}

/// Never prints the key, so a debug log can't leak it.
impl std::fmt::Debug for IssuedServiceKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("IssuedServiceKey")
            .field("account", &self.account)
            .field("key", &"[redacted]")
            .finish()
    }
}

/// Never prints the key, so a debug log can't leak it.
impl std::fmt::Debug for NewServiceKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("NewServiceKey")
            .field("key", &"[redacted]")
            .field("prefix", &self.prefix)
            .field("origin", &self.origin)
            .finish()
    }
}
