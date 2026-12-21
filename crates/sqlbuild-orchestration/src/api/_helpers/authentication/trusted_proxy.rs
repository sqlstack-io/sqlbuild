//! Each request's proxy username resolves through bindings or provisioning, and only from a trusted socket peer.
use crate::api::constants::BROWSER_NAMES;
use crate::api::constants::LOGIN_PAGE;
use dagnet_server::api::models::BrowserOrigin;
use dagnet_server::api::{
    main::browser::cli_login_routes::cli_login_routes, models::BrowserLoginMethod,
};

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

use axum::extract::{ConnectInfo, Request, State};
use axum::middleware::Next;
use axum::response::Response;
use axum::{Extension, Router, middleware};

use crate::api::_helpers::authentication::person_routes::person_routes;
use crate::api::_helpers::authentication::proxy_warnings::warn_plain_http_origin;
use crate::api::constants::{PASSWORD_CSRF_HEADER, PROXY_USER_HEADER};
use crate::api::models::ProxyLogoutUrl;
use crate::authorization::constants::PROXY_PRINCIPAL_PREFIX;
use crate::authorization::constants::SERVICE_KEY_PREFIX;
use dagnet_api::api::constants::HTTP_SCHEME;
use dagnet_api::api::errors::ApiError;
use dagnet_auth::access::main::people::resolve_proxy_person::resolve_proxy_person;
use dagnet_auth::access::models::ProxyPerson;
use dagnet_auth::credentials::models::{AuditContext, AuthenticatedPerson, ServiceKeyIdentity};
use dagnet_server::api::main::identity::canonical_username::canonical_username;
use dagnet_server::api::main::identity::service_key_routes::service_key_routes;
use dagnet_server::api::main::transport::deny::deny;
use dagnet_server::api::main::transport::parse_origin_with::parse_origin_with;
use dagnet_server::api::main::transport::single_header::single_header;
use dagnet_server::api::main::{
    browser::authenticate_browser::authenticate_browser, browser::guard::guard,
    browser::session_header::session_header,
};
use dagnet_server::api::models::{ProxySettings, TrustedProxyAuthentication};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// The trusted-proxy sign-in routes, and the proxy settings they check requests against.
pub(crate) fn router(
    store: &ControlStore,
    settings: TrustedProxyAuthentication,
) -> Result<(Router<ControlStore>, Arc<ProxySettings>), ControlError> {
    let origin = BrowserOrigin(parse_origin_with(&settings.origin, "trusted-proxy", true)?);
    let settings = Arc::new(ProxySettings::new(
        settings,
        (PROXY_USER_HEADER, PASSWORD_CSRF_HEADER),
    )?);
    if origin.0.starts_with(&format!("{HTTP_SCHEME}://")) {
        warn_plain_http_origin(&origin.0);
    }
    let mut routes = Router::new()
        .merge(service_key_routes(
            store,
            person_routes()
                .route_layer(middleware::from_fn_with_state(store.clone(), authenticate)),
            SERVICE_KEY_PREFIX,
            false,
        ))
        .merge(
            dagnet_server::api::main::browser::session_routes::session_routes(store, BROWSER_NAMES),
        )
        .merge(cli_login_routes(BrowserLoginMethod::Proxy, LOGIN_PAGE))
        .layer(middleware::from_fn_with_state(BROWSER_NAMES, guard))
        .layer(middleware::from_fn(note_untrusted_sources));
    if let Some(url) = settings.logout_url.clone() {
        routes = routes.layer(Extension(ProxyLogoutUrl(url)));
    }
    Ok((
        routes
            .layer(Extension(origin))
            .layer(Extension(Arc::clone(&settings))),
        settings,
    ))
}

/// Logs untrusted peers that send the username header before any check can refuse them.
async fn note_untrusted_sources(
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
async fn authenticate(
    State(store): State<ControlStore>,
    Extension(settings): Extension<Arc<ProxySettings>>,
    mut request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    if request.extensions().get::<ServiceKeyIdentity>().is_some() {
        return Ok(next.run(request).await);
    }
    if session_header(request.headers()) {
        return authenticate_browser(State((store, BROWSER_NAMES)), request, next).await;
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
        PROXY_PRINCIPAL_PREFIX,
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
    dagnet_server::health::main::note_request::note_request(|timings| {
        *timings
            .person_id
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(principal_id);
    });
    Ok(next.run(request).await)
}
