use crate::api::_helpers::transport::server_health::{health, livez};
use axum::{Router, routing::get};
/// `/livez` and `/api/health`, which read only the server's memory.
pub fn health_routes<S: Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new()
        .route("/livez", get(livez))
        .route("/api/health", get(health))
}
