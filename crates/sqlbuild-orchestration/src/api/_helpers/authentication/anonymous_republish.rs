//! Republish, its status and the discovered-set read-back take requests without credentials on the locations the server's configuration opens; every other request signs in as before.

use axum::Router;
use axum::extract::{Request, State};
use axum::http::{Method, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use tower::ServiceExt;
use uuid::Uuid;

use crate::api::_helpers::authentication::service_keys::context_of;
use crate::api::_helpers::resources::person_republish;
use crate::credentials::models::{AnonymousRepublish, AnonymousRepublisher, DefaultRole};
use crate::store::models::ControlStore;

/// `routes`, with the three republish routes of each location `settings` opens also taking requests that carry no credentials.
pub(crate) fn admit(
    store: &ControlStore,
    settings: AnonymousRepublish,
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
        (settings, anonymous),
        anonymous_or_signed_in,
    ))
}

/// `request` signed in as before, or, without credentials on a republish route `settings` opens, handed to the anonymous routes as a fresh request carrying only its caller, so the outer router's path parameters aren't counted twice.
async fn anonymous_or_signed_in(
    State((settings, anonymous)): State<(AnonymousRepublish, Router)>,
    request: Request,
    next: Next,
) -> Response {
    if !opened(&settings, &request) {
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
    match anonymous.oneshot(fresh).await {
        Ok(response) => response,
        Err(never) => match never {},
    }
    .into_response()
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
