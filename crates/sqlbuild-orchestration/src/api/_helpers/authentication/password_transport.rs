//! Browser credentials use host-only cookies; peer identity never comes from forwarded headers.

use std::net::SocketAddr;

use axum::extract::{ConnectInfo, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use uuid::Uuid;

use crate::authorization::constants::SERVICE_KEY_PREFIX;
use dagnet_server::api::main::{
    deny::deny, presented_key::presented_key, private_cache_control::private_cache_control,
    single_header::single_header,
};
use dagnet_server::api::models::ProxySettings;

use crate::api::constants::{PASSWORD_COOKIE, PASSWORD_CSRF_COOKIE, PASSWORD_CSRF_HEADER};
use crate::api::models::{BrowserOrigin, ExternalIdentityResponse};
use dagnet_api::api::errors::ApiError;
use dagnet_auth::credentials::constants::PASSWORD_SESSION_SECONDS;
use dagnet_auth::credentials::main::sessions::authenticate_session::authenticate_session;
use dagnet_auth::credentials::models::{
    AuditContext, AuthenticatedPerson, IssuedSession, ServiceKeyIdentity, SessionAccess,
};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// The sign-in and session routes, which never accept a service key.
const SIGN_IN_ROUTES: &str = "/api/auth/";

/// Refuses a trusted peer under another site's `Host`, as a DNS-rebinding page sends, then checks writes.
pub(crate) async fn guard(
    Extension(origin): Extension<BrowserOrigin>,
    mut request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let peer = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .ok_or_else(|| ApiError {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            message: "trusted request peer is unavailable".into(),
            decision_id: None,
            code: None,
            field: None,
            cause: None,
        })?
        .0;
    let context = AuditContext {
        actor: "anonymous".into(),
        granting_role: "authentication".into(),
        request_id: Uuid::now_v7(),
        ip_address: Some(peer.ip().to_canonical()),
    };
    let proxy: Option<std::sync::Arc<ProxySettings>> = request
        .extensions()
        .get::<std::sync::Arc<ProxySettings>>()
        .filter(|settings| settings.trusted_peers.contains(&peer.ip().to_canonical()))
        .cloned();
    let keyed = keyed_caller(&request);
    if let Some(settings) = proxy.as_ref().filter(|_| !keyed) {
        let host = single_header(request.headers(), header::HOST.as_str());
        if !settings.host_allowed(host) {
            settings.note_refused_host(host, peer.ip().to_canonical());
            return Err(ApiError {
                status: StatusCode::FORBIDDEN,
                message: "the Host header does not name this server; add the proxy's host name to \
                          [trusted_proxy] allowed_hosts"
                    .into(),
                decision_id: None,
                code: None,
                field: None,
                cause: None,
            });
        }
    }
    let allowed: bool = if keyed {
        true
    } else if proxy.is_some() {
        proxy_request_allowed(&request, &origin)
    } else {
        browser_request_allowed(&request, &origin)
    };
    let mut response = if !allowed {
        deny(&context)?
    } else {
        request.extensions_mut().insert(context);
        next.run(request).await
    };
    private_cache_control(&mut response);
    response.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    Ok(response)
}

/// A keyed script outside sign-in routes; no page sends a key cross-site, as the server never grants CORS.
fn keyed_caller(request: &Request) -> bool {
    presented_key(request.headers(), SERVICE_KEY_PREFIX).is_some()
        && !request.uri().path().starts_with(SIGN_IN_ROUTES)
}

/// A browser request for this origin's host whose write, if any, comes from the origin itself.
fn browser_request_allowed(request: &Request, origin: &BrowserOrigin) -> bool {
    let authority: Option<&str> = origin.0.split_once("://").map(|(_, authority)| authority);
    single_header(request.headers(), header::HOST.as_str()) == authority
        && origin_allows(request, origin)
}

/// A proxied request for an allowed host; a write needs the origin or the CSRF header, which needs CORS.
fn proxy_request_allowed(request: &Request, origin: &BrowserOrigin) -> bool {
    origin_allows(request, origin)
        || single_header(request.headers(), PASSWORD_CSRF_HEADER)
            .is_some_and(|proof| !proof.is_empty())
}

/// A write from the origin itself, or a read that names no other origin.
fn origin_allows(request: &Request, origin: &BrowserOrigin) -> bool {
    match single_header(request.headers(), header::ORIGIN.as_str()) {
        Some(value) => value == origin.0,
        None => request.method().is_safe() && !request.headers().contains_key(header::ORIGIN),
    }
}

pub(crate) async fn authenticate(
    State(store): State<ControlStore>,
    mut request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    if request.extensions().get::<ServiceKeyIdentity>().is_some() {
        return Ok(next.run(request).await);
    }
    let context = request
        .extensions()
        .get::<AuditContext>()
        .cloned()
        .ok_or_else(|| ApiError {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            message: "trusted authentication context is unavailable".into(),
            decision_id: None,
            code: None,
            field: None,
            cause: None,
        })?;
    let access =
        if request.method().is_safe() || request.headers().contains_key(header::AUTHORIZATION) {
            SessionAccess::Read
        } else {
            SessionAccess::Write {
                csrf: single_header(request.headers(), PASSWORD_CSRF_HEADER).unwrap_or_default(),
            }
        };
    let identity =
        authenticate_session(&store, session_credentials(request.headers()).0, access).await?;
    let Some(identity) = identity else {
        return deny(&context);
    };
    let mut context = context;
    context.actor = format!("principal:{}", identity.principal_id);
    context.granting_role = "browser-session".into();
    request.extensions_mut().insert(context);
    request.extensions_mut().insert(AuthenticatedPerson(
        identity.principal_id,
        Some(identity.session_id),
    ));
    dagnet_server::health::main::note_request::note_request(|timings| {
        *timings
            .person_id
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(identity.principal_id);
    });
    request.extensions_mut().insert(identity);
    Ok(next.run(request).await)
}

/// A CLI session header; other `Authorization` schemes, such as a proxy's own, are not sessions.
pub(crate) fn session_header(headers: &HeaderMap) -> bool {
    single_header(headers, header::AUTHORIZATION.as_str())
        .is_some_and(|value| value.starts_with("Session "))
}

pub(crate) fn session_credentials(headers: &HeaderMap) -> (&str, &str) {
    let cookie = browser_cookie(headers, PASSWORD_COOKIE);
    let authorization = if headers.contains_key(header::AUTHORIZATION) {
        if headers.contains_key(header::COOKIE) {
            return ("", "");
        }
        single_header(headers, header::AUTHORIZATION.as_str())
            .and_then(|value| value.strip_prefix("Session "))
    } else {
        cookie
    };
    (
        authorization.unwrap_or_default(),
        single_header(headers, PASSWORD_CSRF_HEADER).unwrap_or_default(),
    )
}

pub(crate) fn browser_cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let mut session = None;
    for header in headers.get_all(header::COOKIE) {
        let Ok(value) = header.to_str() else {
            return None;
        };
        for cookie in value.split(';') {
            let Some((cookie_name, value)) = cookie.trim().split_once('=') else {
                continue;
            };
            if cookie_name == name {
                if session.is_some() {
                    return None;
                }
                session = Some(value);
            }
        }
    }
    session
}

pub(crate) fn external_session(session: IssuedSession) -> Result<Response, ApiError> {
    let response = Json(ExternalIdentityResponse {
        principal_id: session.identity.principal_id,
        session_id: session.identity.session_id,
        expires_at: session.identity.expires_at,
        csrf_token: session.csrf.clone(),
    })
    .into_response();
    session_cookies(response, &session)
}

pub(crate) fn session_cookies(
    mut response: Response,
    session: &IssuedSession,
) -> Result<Response, ApiError> {
    set_cookie(
        &mut response,
        (PASSWORD_COOKIE, &session.bearer),
        PASSWORD_SESSION_SECONDS,
        (true, "Strict"),
    )?;
    set_cookie(
        &mut response,
        (PASSWORD_CSRF_COOKIE, &session.csrf),
        PASSWORD_SESSION_SECONDS,
        (false, "Strict"),
    )?;
    Ok(response)
}

pub(crate) fn set_cookie(
    response: &mut Response,
    (name, value): (&str, &str),
    max_age: i64,
    (http_only, same_site): (bool, &str),
) -> Result<(), ApiError> {
    let attributes = if http_only { "; HttpOnly" } else { "" };
    let mut cookie = HeaderValue::from_str(&format!(
        "{name}={value}; Path=/; Secure; SameSite={same_site}; Max-Age={max_age}{attributes}"
    ))
    .map_err(|_| ControlError::Invalid("could not encode a session cookie".into()))?;
    cookie.set_sensitive(true);
    response.headers_mut().append(header::SET_COOKIE, cookie);
    Ok(())
}
