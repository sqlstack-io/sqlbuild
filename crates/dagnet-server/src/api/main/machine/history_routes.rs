use crate::api::_helpers::machine::trigger_reads;
use axum::{Router, routing::get};
use dagnet_store::store::models::ControlStore;

pub fn history_routes() -> Router<ControlStore> {
    Router::new()
        .route(
            "/api/locations/{location_id}/targets/{target}/triggers/{trigger_id}/events",
            get(trigger_reads::events),
        )
        .route(
            "/api/locations/{location_id}/targets/{target}/triggers/{trigger_id}/ticks",
            get(trigger_reads::ticks),
        )
}
