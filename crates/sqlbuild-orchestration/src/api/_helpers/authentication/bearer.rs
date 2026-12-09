//! Authenticate machine bearers before buffering; scope checks stay in each owning endpoint.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use axum::extract::{Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::Next;
use axum::response::Response;
use uuid::Uuid;

use crate::api::_helpers::authentication::password_transport::private_cache_control;
use crate::api::_helpers::authentication::service_keys::context_of;
use crate::api::constants::VERSION_HEADER;
use crate::api::errors::ApiError;
use crate::api::models::{ApiErrorCode, DevelopmentAuthorities, DevelopmentScope, ReadResource};
use crate::credentials::main::tokens::authenticate_token::authenticate_token;
use crate::credentials::models::{CredentialScope, TokenIdentity};
use crate::platform::constants::RELEASE_REFUSAL_INTERVAL_SECONDS;
use crate::platform::main::health::record_release_refusal::record_release_refusal;
use crate::store::_helpers::release_version::release_version;
use crate::store::main::{begin::begin, commit::commit, query::query};
use crate::store::models::{ControlStore, Parameter, TransactionMode};

pub(crate) async fn authenticate(
    State(store): State<ControlStore>,
    mut request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let development = request.extensions().get::<DevelopmentScope>().cloned();
    let identity = match bearer(request.headers()) {
        Ok(token) => authenticate_token(&store, token).await?,
        Err(_) if development.is_some() => None,
        Err(error) => return Err(error),
    };
    let machine: bool = identity.is_some();
    let identity = identity
        .or_else(|| {
            development.map(|scope| TokenIdentity {
                token_id: Uuid::nil(),
                scope: CredentialScope::Location {
                    location_id: scope.location_id,
                },
                expires_at: chrono::DateTime::<chrono::Utc>::MAX_UTC,
            })
        })
        .ok_or_else(unauthorized)?;
    if machine && let Err((message, due)) = same_release(request.headers(), &identity) {
        if due && let CredentialScope::Location { location_id } = identity.scope {
            let client: Option<&str> = client_release(request.headers());
            let context = context_of(&request);
            if let Err(error) =
                record_release_refusal(&store, &context, (location_id, client, &message)).await
            {
                eprintln!("couldn't audit a refused location request: {error}");
            }
        }
        return Err(release_refusal(message));
    }
    request.extensions_mut().insert(identity);
    let mut response = next.run(request).await;
    private_cache_control(&mut response);
    Ok(response)
}

pub(crate) fn bearer(headers: &HeaderMap) -> Result<&str, ApiError> {
    headers
        .get(header::AUTHORIZATION)
        .ok_or_else(unauthorized)?
        .to_str()
        .map_err(|_| unauthorized())?
        .strip_prefix("Bearer ")
        .ok_or_else(unauthorized)
}

/// When each credential's refusal for each release it named was last logged and, for a location, audited.
static REFUSED_RELEASES: Mutex<BTreeMap<String, Instant>> = Mutex::new(BTreeMap::new());

/// Refuse a location or worker that names a different SQLBuild release than this server's, or none, before it can poll, claim, publish or report; old and new releases never share work. A development session's own requests carry no bearer and are not checked: its location runs the server's own executable. The refusal says why, and whether it is logged now.
fn same_release(headers: &HeaderMap, identity: &TokenIdentity) -> Result<(), (String, bool)> {
    let server: Option<&str> = release_version();
    let client: Option<&str> = client_release(headers);
    if client == server {
        return Ok(());
    }
    let who: &str = match identity.scope {
        CredentialScope::Location { .. } => "location",
        CredentialScope::Run { .. } => "worker",
    };
    let message: String = release_mismatch(who, client, server.unwrap_or("unknown"));
    let due: bool = refusal_due(format!(
        "{who} {} {}",
        identity.token_id,
        client.unwrap_or_default()
    ));
    if due {
        eprintln!("refused a request: {message}");
    }
    Err((message, due))
}

/// The release a location or worker named in its request, if any.
fn client_release(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(VERSION_HEADER)
        .and_then(|value| value.to_str().ok())
}

/// Whether the refusal `key` names is logged now: at most once an interval, so a retrying location can't flood the log or the audit.
fn refusal_due(key: String) -> bool {
    let mut refused = REFUSED_RELEASES
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let now = Instant::now();
    let interval = Duration::from_secs(RELEASE_REFUSAL_INTERVAL_SECONDS);
    refused.retain(|_, at| now.duration_since(*at) < interval);
    refused.insert(key, now).is_none()
}

/// Refuse a snapshot its location's runtime compiled with a different SQLBuild release than this server's; a worker could not run it.
pub(crate) fn same_snapshot_release(compiled_by: &str) -> Result<(), ApiError> {
    let server: Option<&str> = release_version();
    if server == Some(compiled_by) {
        return Ok(());
    }
    let client: Option<&str> = Some(compiled_by).filter(|version| !version.is_empty());
    Err(release_refusal(release_mismatch(
        "location's runtime",
        client,
        server.unwrap_or("unknown"),
    )))
}

fn release_refusal(message: String) -> ApiError {
    ApiError {
        status: StatusCode::CONFLICT,
        message,
        decision_id: None,
        code: Some(ApiErrorCode::ReleaseMismatch),
        field: None,
        cause: None,
    }
}

/// Why a `who` running release `client`, or a release too old to name one, may not work with a server running `server`.
pub(crate) fn release_mismatch(who: &str, client: Option<&str>, server: &str) -> String {
    let client: String = client.map_or_else(
        || "an older SQLBuild that doesn't name its version".to_owned(),
        |client| format!("SQLBuild {client}"),
    );
    format!(
        "this {who} runs {client} and the server runs SQLBuild {server}; run the same SQLBuild version on both"
    )
}

fn unauthorized() -> ApiError {
    ApiError {
        status: StatusCode::UNAUTHORIZED,
        message: "valid bearer credential required".into(),
        decision_id: None,
        code: None,
        field: None,
        cause: None,
    }
}

/// Reject browser cross-origin and DNS-rebinding requests on the disabled-auth listener.
pub(crate) async fn local_request(
    State(accepted): State<Arc<DevelopmentAuthorities>>,
    request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let valid_host = request.headers().get(header::HOST).is_some_and(|value| {
        value.to_str().is_ok_and(|host| {
            accepted
                .hosts
                .iter()
                .any(|allowed| host.eq_ignore_ascii_case(allowed))
        })
    });
    let valid_origin = request.headers().get(header::ORIGIN).is_none_or(|value| {
        value.to_str().is_ok_and(|origin| {
            accepted
                .origins
                .iter()
                .any(|allowed| origin.eq_ignore_ascii_case(allowed))
        })
    });
    if !valid_host || !valid_origin {
        return Err(ApiError {
            status: StatusCode::FORBIDDEN,
            message: "development API requires a local authority and origin".into(),
            decision_id: None,
            code: None,
            field: None,
            cause: None,
        });
    }
    Ok(next.run(request).await)
}

pub(crate) fn require_location(
    identity: &TokenIdentity,
    location_id: Uuid,
) -> Result<(), ApiError> {
    if identity.scope != (CredentialScope::Location { location_id }) {
        return Err(ApiError {
            status: StatusCode::FORBIDDEN,
            message: "credential does not authorize this location".into(),
            decision_id: None,
            code: None,
            field: None,
            cause: None,
        });
    }
    Ok(())
}

/// A guessed resource ID never widens the already authenticated location and target.
pub(crate) async fn require_resource(
    store: &ControlStore,
    (location_id, target): (Uuid, &str),
    (resource, id): (ReadResource, Uuid),
) -> Result<(), ApiError> {
    let (statement, missing) = match resource {
        ReadResource::Run => (
            "SELECT run_id FROM sqb_runs WHERE run_id=$1 AND location_id=$2 AND target=$3",
            "run not found",
        ),
        ReadResource::Trigger => (
            "SELECT trigger_id FROM sqb_triggers WHERE trigger_id=$1 AND location_id=$2 AND target=$3",
            "trigger not found",
        ),
    };
    let transaction = begin(store, TransactionMode::Read).await?;
    let (transaction, rows) = query(
        transaction,
        statement,
        vec![
            Parameter::Id(id),
            Parameter::Id(location_id),
            Parameter::Text(target.into()),
        ],
    )
    .await?;
    commit(transaction).await?;
    if rows.is_empty() {
        return Err(ApiError {
            status: StatusCode::NOT_FOUND,
            message: missing.into(),
            decision_id: None,
            code: None,
            field: None,
            cause: None,
        });
    }
    Ok(())
}
