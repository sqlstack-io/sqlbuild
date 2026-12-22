//! Each request's proxy username resolves through bindings or provisioning, and only from a trusted socket peer.
use crate::api::models::{LoginPage, ProxySettings};
use axum::Extension;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

use crate::api::main::identity::_canonical_username::canonical_username;
use crate::api::main::transport::_deny::deny;
use crate::api::main::transport::_single_header::single_header;
use crate::api::main::{
    browser::_authenticate_browser::authenticate_browser, browser::_session_header::session_header,
};
use axum::extract::{ConnectInfo, Request, State};
use axum::middleware::Next;
use axum::response::Response;
use dagnet_api::api::errors::ApiError;
use dagnet_auth::access::main::people::resolve_proxy_person::resolve_proxy_person;
use dagnet_auth::access::models::ProxyPerson;
use dagnet_auth::credentials::models::{AuditContext, AuthenticatedPerson, ServiceKeyIdentity};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
/// Logs untrusted peers that send the username header before any check can refuse them.
pub(crate) async fn note_untrusted_sources(
    Extension(settings): Extension<Arc<ProxySettings>>,
    request: Request,
    next: Next,
) -> Response {
    let peer: Option<IpAddr> = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ConnectInfo(peer)| peer.ip().to_canonical());
    if let Some(peer) = peer
        && !settings.trusted_peers.contains(&peer)
        && request.headers().contains_key(&settings.username_header)
    {
        settings.note_untrusted_source(peer);
    }
    next.run(request).await
}

/// A CLI session credential authenticates as a session; otherwise the trusted proxy's username does.
pub(crate) async fn authenticate(
    State((store, page)): State<(ControlStore, LoginPage)>,
    Extension(settings): Extension<Arc<ProxySettings>>,
    mut request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    if request.extensions().get::<ServiceKeyIdentity>().is_some() {
        return Ok(next.run(request).await);
    }
    if session_header(request.headers()) {
        return authenticate_browser(State((store, page.browser)), request, next).await;
    }
    let Some(mut context) = request.extensions().get::<AuditContext>().cloned() else {
        return Err(
            ControlError::Invalid("trusted authentication context is unavailable".into()).into(),
        );
    };
    if !context
        .ip_address
        .is_some_and(|peer| settings.trusted_peers.contains(&peer))
    {
        return deny(&context);
    }
    let Some(username) = single_header(request.headers(), settings.username_header.as_str())
        .and_then(canonical_username)
    else {
        return deny(&context);
    };
    let binding = settings.identities.get(&username).copied();
    let principal_id = match resolve_proxy_person(
        &store,
        &context,
        (&username, binding, settings.provision),
        page.principal_prefix,
    )
    .await?
    {
        ProxyPerson::Person(principal_id) => principal_id,
        ProxyPerson::Refused => return deny(&context),
        ProxyPerson::NameTaken => {
            settings.note_taken_username(&username);
            return deny(&context);
        }
    };
    context.actor = format!("principal:{principal_id}");
    context.granting_role = "trusted-proxy".into();
    let profile = settings.profile(request.headers());
    request.extensions_mut().insert(context);
    request.extensions_mut().insert(profile);
    request
        .extensions_mut()
        .insert(AuthenticatedPerson(principal_id, None));
    crate::health::main::note_request::note_request(|timings| {
        *timings
            .person_id
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(principal_id);
    });
    Ok(next.run(request).await)
}
