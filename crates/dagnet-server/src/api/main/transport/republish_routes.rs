//! Mount the same two operations behind person authentication or explicitly enabled anonymous republish.
use crate::api::_helpers::transport::republish::{read, request};
use axum::{
    Router,
    routing::{get, post},
};
use dagnet_store::store::models::ControlStore;

pub fn republish_routes<H: crate::api::types::RepublishHost>() -> Router<ControlStore> {
    Router::new()
        .route(
            "/api/control/locations/{location_id}/targets/{target}/republish",
            post(request::<H>),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/republish/{request_id}",
            get(read::<H>),
        )
}
