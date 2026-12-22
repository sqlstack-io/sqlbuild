use crate::api::{
    _helpers::transport::presented_key::presented_key,
    main::transport::_single_header::single_header,
    models::{BrowserNames, BrowserOrigin, ProxySettings},
};
use axum::{
    extract::{ConnectInfo, Request},
    http::{StatusCode, header},
};
use dagnet_api::api::errors::ApiError;
use dagnet_auth::credentials::models::AuditContext;
use std::net::SocketAddr;
use uuid::Uuid;
/// The sign-in and session routes, which never accept a service key.
const SIGN_IN_ROUTES: &str = "/api/auth/";
pub(crate) fn check_request(
    request: &Request,
    origin: &BrowserOrigin,
    names: BrowserNames,
) -> Result<(AuditContext, bool), ApiError> {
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
    let keyed = keyed_caller(request, names);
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
        proxy_request_allowed(request, origin, names)
    } else {
        browser_request_allowed(request, origin)
    };
    Ok((context, allowed))
}
/// A keyed script outside sign-in routes; no page sends a key cross-site, as the server never grants CORS.
fn keyed_caller(request: &Request, names: BrowserNames) -> bool {
    presented_key(request.headers(), names.key_prefix).is_some()
        && !request.uri().path().starts_with(SIGN_IN_ROUTES)
}

/// A browser request for this origin's host whose write, if any, comes from the origin itself.
fn browser_request_allowed(request: &Request, origin: &BrowserOrigin) -> bool {
    let authority: Option<&str> = origin.0.split_once("://").map(|(_, authority)| authority);
    single_header(request.headers(), header::HOST.as_str()) == authority
        && origin_allows(request, origin)
}

/// A proxied request for an allowed host; a write needs the origin or the CSRF header, which needs CORS.
fn proxy_request_allowed(request: &Request, origin: &BrowserOrigin, names: BrowserNames) -> bool {
    origin_allows(request, origin)
        || single_header(request.headers(), names.csrf_header)
            .is_some_and(|proof| !proof.is_empty())
}

/// A write from the origin itself, or a read that names no other origin.
fn origin_allows(request: &Request, origin: &BrowserOrigin) -> bool {
    match single_header(request.headers(), header::ORIGIN.as_str()) {
        Some(value) => value == origin.0,
        None => request.method().is_safe() && !request.headers().contains_key(header::ORIGIN),
    }
}
