//! Authenticate machine bearers before buffering; scope checks stay in each owning endpoint.

use std::borrow::Cow;
use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::Next;
use axum::response::Response;
use uuid::Uuid;

use crate::api::models::ReadResource;
use crate::platform::main::health::record_release_refusal::record_release_refusal;
use crate::releases::constants::VERSION_HEADER;
use crate::releases::main::release_version::release_version;
use dagnet_api::api::errors::ApiError;
use dagnet_api::api::models::ApiErrorCode;
use dagnet_auth::credentials::main::tokens::authenticate_token::authenticate_token;
use dagnet_auth::credentials::models::{CredentialScope, TokenIdentity};
use dagnet_server::api::main::transport::context_of::context_of;
use dagnet_server::api::main::transport::private_cache_control::private_cache_control;
use dagnet_server::api::models::DevelopmentAuthorities;
use dagnet_server::api::models::DevelopmentScope;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter, TransactionMode};

/// Authenticate a machine bearer and refuse one on another SQLBuild release; a location's refusal is audited, and a failed audit write never replaces the refusal it reads.
pub(crate) async fn authenticate(
    State(store): State<ControlStore>,
    mut request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let development = request.extensions().get::<DevelopmentScope>().cloned();
    let worker_report = request
        .extensions()
        .get::<axum::extract::MatchedPath>()
        .is_some_and(|path| {
            matches!(
                path.as_str(),
                crate::api::constants::HEARTBEAT_PATH | crate::api::constants::RUN_EVENT_PATH
            )
        });
    let liveness = request
        .extensions()
        .get::<crate::liveness::models::Liveness>()
        .filter(|_| worker_report);
    let identity = match bearer(request.headers()) {
        Ok(token) => match liveness {
            Some(handle) => handle.authenticate(token).await?,
            None => authenticate_token(&store, token).await?,
        },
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
    if machine && let Err(message) = same_release(request.headers(), &identity) {
        if let CredentialScope::Location { location_id } = identity.scope {
            let client = client_release(request.headers());
            let context = context_of(&request);
            let refusal = (location_id, client.as_deref(), message.as_str());
            drop(record_release_refusal(&store, &context, refusal).await);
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

/// Refuse a location or worker that names a different SQLBuild release than this server's, or none, before it can poll, claim, publish or report; old and new releases never share work. A development session's own requests carry no bearer and are not checked: its location runs the server's own executable. The request-ID layer logs each refusal.
fn same_release(headers: &HeaderMap, identity: &TokenIdentity) -> Result<(), String> {
    let server: Option<&str> = release_version();
    let client = client_release(headers);
    if client.as_deref() == server {
        return Ok(());
    }
    let who: &str = match identity.scope {
        CredentialScope::Location { .. } => "location",
        CredentialScope::Run { .. } => "worker",
    };
    Err(release_mismatch(
        who,
        client.as_deref(),
        server.unwrap_or("unknown"),
    ))
}

/// The release a location or worker named in its request, if it named one; a name that isn't UTF-8 is kept, lossily, as another release.
fn client_release(headers: &HeaderMap) -> Option<Cow<'_, str>> {
    headers
        .get(VERSION_HEADER)
        .map(|value| String::from_utf8_lossy(value.as_bytes()))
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
