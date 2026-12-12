//! Republish, its status and the discovered-set read-back take requests without credentials on the locations the server's configuration opens, when they name this server as a signed-in browser request must; every other request signs in as before.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

use axum::Router;
use axum::extract::{ConnectInfo, Request, State};
use axum::http::uri::Authority;
use axum::http::{HeaderValue, Method, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use tower::ServiceExt;
use uuid::Uuid;

use crate::api::_helpers::authentication::password_transport::{
    private_cache_control, single_header,
};
use crate::api::_helpers::authentication::proxy_settings::ProxySettings;
use crate::api::_helpers::authentication::service_keys::context_of;
use crate::api::_helpers::resources::person_republish;
use crate::credentials::models::{AnonymousRepublish, AnonymousRepublisher, DefaultRole};
use crate::store::models::ControlStore;

/// The server's anonymous republish setting, the routes it opens, and the browser origin and trusted proxy a request must name.
type Admission = (
    AnonymousRepublish,
    Router,
    (Option<String>, Option<Arc<ProxySettings>>),
);

/// `routes`, with the three republish routes of each location `settings` opens also taking requests that carry no credentials and name this server: the host of its browser `origin`, an allowed host of its trusted `proxy`, or an IP address.
pub(crate) fn admit(
    store: &ControlStore,
    (settings, origin, proxy): (
        AnonymousRepublish,
        Option<String>,
        Option<Arc<ProxySettings>>,
    ),
    routes: Router<ControlStore>,
) -> Router<ControlStore> {
    let anonymous: Router = Router::new()
        .route(
            "/api/control/locations/{location_id}/targets/{target}/republish",
            post(person_republish::request),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/republish/{request_id}",
            get(person_republish::read),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/discovered",
            get(person_republish::discovered),
        )
        .with_state(store.clone());
    routes.layer(middleware::from_fn_with_state(
        (settings, anonymous, (origin, proxy)),
        anonymous_or_signed_in,
    ))
}

/// `request` signed in as before, or, without credentials on a republish route `settings` opens and naming this server, handed to the anonymous routes as a fresh request carrying only its caller, so the outer router's path parameters aren't counted twice; its answer is never stored.
async fn anonymous_or_signed_in(
    State((settings, anonymous, (origin, proxy))): State<Admission>,
    request: Request,
    next: Next,
) -> Response {
    if !opened(&settings, &request)
        || proxy
            .as_ref()
            .is_some_and(|proxy| request.headers().contains_key(&proxy.username_header))
        || !addressed_here(&request, (origin.as_deref(), proxy.as_deref()))
    {
        return next.run(request).await;
    }
    let mut context = context_of(&request);
    context.actor = context.ip_address.map_or_else(
        || "anonymous".into(),
        |address| format!("anonymous from {address}"),
    );
    context.granting_role = "anonymous-republish".into();
    let (parts, body) = request.into_parts();
    let mut fresh = Request::new(body);
    *fresh.method_mut() = parts.method;
    *fresh.uri_mut() = parts.uri;
    *fresh.version_mut() = parts.version;
    *fresh.headers_mut() = parts.headers;
    let extensions = fresh.extensions_mut();
    extensions.insert(context);
    extensions.insert(AnonymousRepublisher);
    extensions.insert(DefaultRole::None);
    let mut response = match anonymous.oneshot(fresh).await {
        Ok(response) => response,
        Err(never) => match never {},
    }
    .into_response();
    private_cache_control(&mut response);
    response.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    response
}

/// Whether `request`'s `Host` names this server, as a page that renamed it through DNS can't, and any browser `Origin` is the server's or the host the request addresses.
fn addressed_here(
    request: &Request,
    (origin, proxy): (Option<&str>, Option<&ProxySettings>),
) -> bool {
    let headers = request.headers();
    let host = single_header(headers, header::HOST.as_str());
    let peer: Option<IpAddr> = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ConnectInfo(peer)| peer.ip().to_canonical());
    let named = host.is_some_and(|host| {
        origin
            .and_then(|origin| origin.split_once("://"))
            .map(|(_, authority)| authority)
            == Some(host)
            || host.parse::<Authority>().is_ok_and(|authority| {
                !authority.as_str().contains('@')
                    && authority
                        .host()
                        .trim_start_matches('[')
                        .trim_end_matches(']')
                        .parse::<IpAddr>()
                        .is_ok_and(|address| !address.is_unspecified())
            })
    }) || proxy.is_some_and(|proxy| {
        peer.is_some_and(|peer| proxy.trusted_peers.contains(&peer)) && proxy.host_allowed(host)
    });
    let same_origin = match single_header(headers, header::ORIGIN.as_str()) {
        Some(value) => {
            origin == Some(value) || value.split_once("://").map(|(_, authority)| authority) == host
        }
        None => !headers.contains_key(header::ORIGIN),
    };
    named && same_origin
}

/// Whether `request` carries no credentials at all and goes to a republish route of a location `settings` opens.
fn opened(settings: &AnonymousRepublish, request: &Request) -> bool {
    let headers = request.headers();
    if headers.contains_key(header::AUTHORIZATION) || headers.contains_key(header::COOKIE) {
        return false;
    }
    let segments: Vec<&str> = request.uri().path().split('/').collect();
    let location = match (request.method(), segments.as_slice()) {
        (
            &Method::POST,
            [
                "",
                "api",
                "control",
                "locations",
                location,
                "targets",
                _,
                "republish",
            ],
        )
        | (
            &Method::GET,
            [
                "",
                "api",
                "control",
                "locations",
                location,
                "targets",
                _,
                "republish",
                _,
            ]
            | [
                "",
                "api",
                "control",
                "locations",
                location,
                "targets",
                _,
                "discovered",
            ],
        ) => *location,
        _ => return false,
    };
    Uuid::parse_str(location).is_ok_and(|location_id| settings.allows(location_id))
}
