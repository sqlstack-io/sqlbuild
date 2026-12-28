//! The API's routes with the extensions every request reads, and the layers around them.

use std::sync::Arc;

use axum::{Extension, Router, middleware};
use sqlbuild_recall::records::models::ServerRequestFacts;
use tokio::sync::{broadcast, mpsc, watch};

use crate::api::_helpers::resources::router::router;
use crate::api::_helpers::resources::ui_assets::UI_ASSETS;
use crate::api::main::openapi_document::openapi_document;
use crate::api::models::ServerFacts;
use crate::health::models::RequestRecording;
use crate::node_states::types::NodeStateCache;
use crate::runs::types::RunHandoff;
use dagnet_server::api::main::transport::health_routes::health_routes;
use dagnet_server::api::main::transport::time_request::time_request;
use dagnet_server::api::models::ChangeFeed;
use dagnet_server::api::models::DevelopmentScope;
use dagnet_server::changes::types::ChangeMessage;
use dagnet_server::health::models::Liveness;
use dagnet_server::health::models::ServerHealth;
use dagnet_store::store::models::ControlStore;

/// Every API route over `store`, with the change feed, node states, run handoff and server facts, each request timed against the server's slow-request limit and Recall threshold, and recorded through `recorded`.
pub(crate) fn application_router(
    store: &ControlStore,
    (sender, stopped): (broadcast::Sender<ChangeMessage>, watch::Receiver<bool>),
    (authentication_routes, recorded): (Router<ControlStore>, mpsc::Sender<ServerRequestFacts>),
    (node_states, (images, planner), facts): (NodeStateCache, RunHandoff, ServerFacts),
) -> (Router, Liveness) {
    let feed = ChangeFeed {
        sender,
        stopped,
        browser: crate::api::constants::BROWSER_NAMES,
    };
    let recording = RequestRecording {
        slow: facts.slow_request.0,
        recall: facts.server_request_threshold.0,
        server_id: facts.health.server_id(),
        queue: recorded,
        dropped: Arc::clone(&facts.health.dropped_requests),
    };
    let liveness = Liveness::server(store);
    let application = router(store, feed.clone()).merge(health_routes());
    let application = application
        .merge(super::snapshots::checkout_routes(
            store,
            facts.publication_targets.clone(),
        ))
        .merge(authentication_routes.layer(Extension(feed)))
        .layer(Extension(facts.publication_targets.clone()))
        .route_layer(middleware::from_fn_with_state(
            recording,
            time_request::<RequestRecording>,
        ))
        .layer(Extension(facts.health.clone()))
        .layer(Extension(node_states))
        .layer(Extension(liveness.clone()))
        .layer(Extension(Arc::new(images)))
        .layer(Extension(Arc::new(crate::runs::models::PlannerSelection(
            Arc::clone(&planner),
        ))))
        .layer(Extension(Arc::new(crate::runs::models::SqlRunHost {
            run_logs: facts.run_logs,
        })))
        .layer(Extension(facts.pool_caps.clone()))
        .layer(Extension(planner))
        .layer(Extension(facts.statistics))
        .layer(Extension(facts.attention_snooze))
        .layer(Extension(facts.stale_claim_timeout))
        .layer(Extension(facts.output.clone()))
        .layer(Extension(facts.cli_login))
        .layer(Extension(facts))
        .with_state(store.clone());
    (application, liveness)
}

/// The development UI, the Host and Origin guard of a development scope, and the response layers.
pub(crate) fn development_application(
    application: Router,
    (scope, health): (Option<DevelopmentScope>, &ServerHealth),
    address: std::net::SocketAddr,
) -> Router {
    dagnet_server::process::main::application::application(
        application,
        (scope, address),
        (
            health.clone(),
            dagnet_core::redaction::main::redact_text::redact_text,
        ),
        (UI_ASSETS, openapi_document),
    )
}
