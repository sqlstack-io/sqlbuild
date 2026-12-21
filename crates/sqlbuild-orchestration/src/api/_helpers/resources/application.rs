//! The API's routes with the extensions every request reads, and the layers around them.

use std::sync::Arc;

use axum::Json;
use axum::routing::get;
use axum::{Extension, Router, middleware};
use sqlbuild_recall::records::models::ServerRequestFacts;
use tokio::sync::{broadcast, mpsc, watch};
use tower_http::compression::CompressionLayer;

use crate::api::_helpers::authentication::bearer::local_request;
use crate::api::_helpers::resources::compression::compress_reads_only;
use crate::api::_helpers::resources::request_ids::identify_request;
use crate::api::_helpers::resources::router::router;
use crate::api::_helpers::resources::server_errors::generic_server_errors;
use crate::api::_helpers::resources::server_health::health_routes;
use crate::api::_helpers::resources::slow_requests::time_request;
use crate::api::_helpers::resources::ui_assets::UI_ASSETS;
use crate::api::main::openapi_document::openapi_document;
use crate::api::models::{ChangeFeed, ServerFacts};
use crate::changes::models::ChangeMessage;
use crate::health::models::{RequestRecording, ServerHealth};
use crate::liveness::models::Liveness;
use crate::node_states::models::NodeStateCache;
use crate::runs::types::RunHandoff;
use dagnet_server::api::main::transport::development_authorities::development_authorities;
use dagnet_server::api::main::transport::serve_ui::serve_ui;
use dagnet_server::api::models::DevelopmentScope;
use dagnet_store::store::models::ControlStore;

/// Every API route over `store`, with the change feed, node states, run handoff and server facts, each request timed against the server's slow-request limit and Recall threshold, and recorded through `recorded`.
pub(crate) fn application_router(
    store: &ControlStore,
    (sender, stopped): (broadcast::Sender<ChangeMessage>, watch::Receiver<bool>),
    (authentication_routes, recorded): (Router<ControlStore>, mpsc::Sender<ServerRequestFacts>),
    (node_states, (images, planner), facts): (NodeStateCache, RunHandoff, ServerFacts),
) -> (Router, Liveness) {
    let feed = ChangeFeed { sender, stopped };
    let recording = RequestRecording {
        slow: facts.slow_request.0,
        recall: facts.server_request_threshold.0,
        server_id: facts.health.server_id,
        queue: recorded,
        dropped: Arc::clone(&facts.health.dropped_requests),
    };
    let liveness = Liveness::server(store);
    let application = router(store, feed.clone())
        .merge(health_routes())
        .merge(authentication_routes.layer(Extension(feed)))
        .route_layer(middleware::from_fn_with_state(recording, time_request))
        .layer(Extension(facts.health.clone()))
        .layer(Extension(node_states))
        .layer(Extension(liveness.clone()))
        .layer(Extension(Arc::new(images)))
        .layer(Extension(planner))
        .layer(Extension(facts.statistics))
        .layer(Extension(facts))
        .with_state(store.clone())
        .route(
            "/api/openapi.json",
            get(|| async { Json(openapi_document()) }),
        );
    (application, liveness)
}

/// The development UI, the Host and Origin guard of a development scope, and the response layers.
pub(crate) fn development_application(
    application: Router,
    (scope, health): (Option<DevelopmentScope>, &ServerHealth),
    address: std::net::SocketAddr,
) -> Router {
    let application = serve_ui(application, UI_ASSETS);
    let application = match scope {
        Some(scope) => {
            let accepted = Arc::new(development_authorities(address, &scope.allowed_hosts));
            application
                .layer(Extension(scope))
                .layer(middleware::from_fn_with_state(accepted, local_request))
        }
        None => application,
    };
    application
        .layer(middleware::map_response(generic_server_errors))
        .layer(middleware::from_fn_with_state(
            health.clone(),
            identify_request,
        ))
        .layer(CompressionLayer::new())
        .layer(middleware::from_fn(compress_reads_only))
}
