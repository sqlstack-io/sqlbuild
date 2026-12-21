//! Requests without credentials that name this server as a signed-in browser request must: republish, its status and the discovered-set read-back on the locations the server's configuration opens, and run lists, run details and run logs where `[server.anonymous_run_reads]` opens them. Every other request signs in as before.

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

use crate::api::_helpers::resources::{person_operations, person_reads, person_republish};
use crate::api::models::ServerFacts;
use crate::api::models::{AnonymousRepublish, AnonymousRepublisher, AnonymousRunReads};
use dagnet_auth::credentials::constants::ANONYMOUS_PRINCIPAL;
use dagnet_auth::credentials::models::AuthenticatedPerson;
use dagnet_server::api::main::transport::context_of::context_of;
use dagnet_server::api::main::{
    transport::private_cache_control::private_cache_control,
    transport::single_header::single_header,
};
use dagnet_server::api::models::DefaultRole;
use dagnet_server::api::models::ProxySettings;
use dagnet_store::store::models::ControlStore;

/// What the server opens to requests without credentials.
pub(crate) type AnonymousSettings = (AnonymousRepublish, AnonymousRunReads);

/// The server's anonymous settings, the routes they open, and the browser origin and trusted proxy a request must name.
type Admission = (
    AnonymousSettings,
    (Router, Router),
    (Option<String>, Option<Arc<ProxySettings>>),
);

/// Which anonymous routes a request without credentials goes to.
enum Opening {
    Republish,
    RunReads,
}

/// `routes`, with the republish routes of each location `settings` opens, and the run read routes when it opens them, also taking requests that carry no credentials and name this server: the host of its browser `origin`, an allowed host of its trusted `proxy`, or an IP address.
pub(crate) fn admit(
    store: &ControlStore,
    (settings, origin, proxy): (
        AnonymousSettings,
        Option<String>,
        Option<Arc<ProxySettings>>,
    ),
    routes: Router<ControlStore>,
) -> Router<ControlStore> {
    let republish: Router = Router::new()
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
    let run_reads: Router = Router::new()
        .route(
            "/api/control/locations/{location_id}/targets/{target}/runs",
            get(person_operations::recent_runs),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/family",
            get(person_reads::run_family),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/nodes",
            get(person_reads::run_nodes),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/root-failures",
            get(person_reads::run_root_failures),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/output/lines",
            get(person_reads::run_output_lines),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/nodes/{node_key}/error",
            get(person_reads::run_node_error),
        )
        .with_state(store.clone());
    routes.layer(middleware::from_fn_with_state(
        (settings, (republish, run_reads), (origin, proxy)),
        anonymous_or_signed_in,
    ))
}

/// `request` signed in as before, or, without credentials on a route `settings` opens and naming this server, handed to the anonymous routes as a fresh request carrying only its caller and the server's facts, so the outer router's path parameters aren't counted twice; its answer is never stored.
async fn anonymous_or_signed_in(
    State((settings, (republish, run_reads), (origin, proxy))): State<Admission>,
    request: Request,
    next: Next,
) -> Response {
    let Some(opening) = opened(&settings, &request) else {
        return next.run(request).await;
    };
    if proxy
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
    let (parts, body) = request.into_parts();
    let mut fresh = Request::new(body);
    *fresh.method_mut() = parts.method;
    *fresh.uri_mut() = parts.uri;
    *fresh.version_mut() = parts.version;
    *fresh.headers_mut() = parts.headers;
    let extensions = fresh.extensions_mut();
    if let Some(facts) = parts.extensions.get::<ServerFacts>() {
        extensions.insert(facts.clone());
    }
    let anonymous = match opening {
        Opening::Republish => {
            context.granting_role = "anonymous-republish".into();
            extensions.insert(AnonymousRepublisher);
            extensions.insert(DefaultRole::None);
            republish
        }
        Opening::RunReads => {
            context.granting_role = "anonymous-run-reads".into();
            extensions.insert(AuthenticatedPerson(ANONYMOUS_PRINCIPAL, None));
            extensions.insert(DefaultRole::AnonymousRunReader {
                evidence: settings.1.evidence,
            });
            run_reads
        }
    };
    extensions.insert(context);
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

/// Where `request` goes when it carries no credentials at all: a republish route of a location `settings` opens, or a run read route while run reads are open. Output and node error reads open only when run reads include evidence; otherwise they go to sign-in, so a request without credentials can't write a refusal's audit row each time.
fn opened((republish, run_reads): &AnonymousSettings, request: &Request) -> Option<Opening> {
    let headers = request.headers();
    if headers.contains_key(header::AUTHORIZATION) || headers.contains_key(header::COOKIE) {
        return None;
    }
    let segments: Vec<&str> = request.uri().path().split('/').collect();
    let (location, opening) = match (request.method(), segments.as_slice()) {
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
        ) => (*location, Opening::Republish),
        (
            &Method::GET,
            [
                "",
                "api",
                "control",
                "locations",
                location,
                "targets",
                _,
                "runs",
            ]
            | [
                "",
                "api",
                "control",
                "locations",
                location,
                "targets",
                _,
                "runs",
                _,
                "family" | "nodes" | "root-failures",
            ],
        ) if run_reads.enabled => (*location, Opening::RunReads),
        (
            &Method::GET,
            [
                "",
                "api",
                "control",
                "locations",
                location,
                "targets",
                _,
                "runs",
                _,
                "output",
                "lines",
            ]
            | [
                "",
                "api",
                "control",
                "locations",
                location,
                "targets",
                _,
                "runs",
                _,
                "nodes",
                _,
                "error",
            ],
        ) if run_reads.enabled && run_reads.evidence => (*location, Opening::RunReads),
        _ => return None,
    };
    let admitted = Uuid::parse_str(location).is_ok_and(|location_id| match opening {
        Opening::Republish => republish.allows(location_id),
        Opening::RunReads => true,
    });
    admitted.then_some(opening)
}
