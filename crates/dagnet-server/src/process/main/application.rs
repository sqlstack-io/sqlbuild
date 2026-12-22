//! Keep the UI and public contract inside the listener guard and request middleware.
use crate::api::main::transport::{
    compress_reads_only::compress_reads_only, generic_server_errors::generic_server_errors,
    guard_listener::guard_listener, identify_request::identify_request, serve_ui::serve_ui,
};
use crate::api::models::{DevelopmentScope, UiAsset};
use crate::api::types::RedactText;
use crate::health::models::ServerHealth;
use axum::{Json, Router, middleware, routing::get};
use tower_http::compression::CompressionLayer;

pub fn application(
    routes: Router,
    (scope, address): (Option<DevelopmentScope>, std::net::SocketAddr),
    (health, redact): (ServerHealth, RedactText),
    (assets, document): (&'static [UiAsset], fn() -> utoipa::openapi::OpenApi),
) -> Router {
    let routes = routes.route(
        "/api/openapi.json",
        get(move || async move { Json(document()) }),
    );
    let routes = serve_ui(routes, assets);
    guard_listener(routes, scope, address)
        .layer(middleware::map_response(generic_server_errors))
        .layer(middleware::from_fn_with_state(
            (health, redact),
            identify_request,
        ))
        .layer(CompressionLayer::new())
        .layer(middleware::from_fn(compress_reads_only))
}
