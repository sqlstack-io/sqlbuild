//! Credentials identify a caller; principal permissions are a separate authorization decision.

use std::net::IpAddr;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::credentials::constants::DEFAULT_AUDIT_RETENTION_DAYS;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ChangeKey;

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

    pub fn cutoff(self, now: DateTime<Utc>) -> DateTime<Utc> {
        now - chrono::Duration::days(i64::from(self.days))
    }

    pub fn kept_days(self) -> u16 {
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

/// The person a request authenticated as, and their session unless a trusted proxy vouched.
#[derive(Clone, Copy, Debug)]
pub struct AuthenticatedPerson(pub Uuid, pub Option<Uuid>);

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
pub struct StartedLogin {
    pub browser_code: String,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug)]
pub enum ClaimedLogin {
    Pending,
    Unavailable,
    Authenticated(IssuedSession),
}

#[derive(Debug, Deserialize)]
pub struct StoredLogin {
    pub client_hash: String,
    pub principal_id: Option<Uuid>,
    pub session_id: Option<Uuid>,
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
pub struct OidcFlowStart {
    pub state: openidconnect::CsrfToken,
    pub browser: openidconnect::CsrfToken,
    pub nonce: openidconnect::Nonce,
    pub pkce_verifier: openidconnect::PkceCodeVerifier,
}

#[derive(Debug, Deserialize)]
pub struct StoredOidcFlow {
    pub flow_id: Uuid,
    pub browser_hash: String,
    pub nonce: openidconnect::Nonce,
    pub pkce_verifier: openidconnect::PkceCodeVerifier,
}

#[derive(Debug, Deserialize)]
pub struct StoredSession {
    #[serde(flatten)]
    pub identity: SessionIdentity,
    pub secret_hash: String,
    pub csrf_hash: String,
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
pub struct StoredToken {
    pub token_id: Uuid,
    pub scope_json: CredentialScope,
    pub secret_hash: String,
    pub expires_at: DateTime<Utc>,
}

/// How a service account key came to be: issued by the server, or chosen by its owner and imported.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ServiceKeyOrigin {
    Issued,
    Imported,
}

impl ServiceKeyOrigin {
    /// The stored text, as the store's check constraint names it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Issued => "issued",
            Self::Imported => "imported",
        }
    }
}

/// The service account a request's key authenticated, and when that key was last recorded as used.
#[derive(Clone, Copy, Debug)]
pub struct ServiceKeyIdentity {
    pub principal_id: Uuid,
    pub key_id: Uuid,
    pub last_used_at: Option<DateTime<Utc>>,
}

/// A stored key as authentication reads it, with whether its account is disabled.
#[derive(Debug, Deserialize)]
pub struct ServiceKeyState {
    pub key_id: Uuid,
    pub principal_id: Uuid,
    pub expires_at: Option<DateTime<Utc>>,
    pub revoked_at: Option<DateTime<Utc>>,
    pub last_used_at: Option<DateTime<Utc>>,
    pub disabled_at: Option<DateTime<Utc>>,
}

/// A key made for a service account, returned only once, and its non-secret prefix.
#[derive(Debug)]
pub struct NewServiceKey {
    pub key: ServiceKey,
    pub prefix: String,
    pub origin: ServiceKeyOrigin,
}

/// What a presented key turned out to be.
#[derive(Clone, Copy, Debug)]
pub enum ServiceKeyCheck {
    Accepted(ServiceKeyIdentity),
    /// A key the store knows, refused because its account is disabled or it was stopped or expired.
    Refused {
        principal_id: Uuid,
        key_id: Uuid,
        reason: &'static str,
    },
    Unknown,
}

/// A whole service account key, which its owner sees only once.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ServiceKey(pub String);

/// Never prints the key, so a debug log can't leak it.
impl std::fmt::Debug for ServiceKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("[redacted]")
    }
}

/// A principal signs in as a person, or calls with an API key as a service account.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PrincipalKind {
    Person,
    Service,
}

/// What credentials change, as a store change key; it encodes as `"Credentials"`, the key every host's change resolver reads as a credentials change.
#[derive(Clone, Copy, Debug, Serialize)]
pub enum CredentialChange {
    Credentials,
}

impl From<CredentialChange> for ChangeKey {
    fn from(change: CredentialChange) -> Self {
        Self(serde_json::to_string(&change).unwrap_or_default())
    }
}
