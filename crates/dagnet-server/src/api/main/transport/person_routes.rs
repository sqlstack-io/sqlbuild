//! Mount behind the person sign-in middleware, never on the public exchange router.
use crate::access::types::AuditAccess;
use crate::api::_helpers::{
    browser::cli_login::approve,
    transport::{audit::read, server_health::details},
};
use axum::{
    Router,
    routing::{get, post},
};
use dagnet_api::api::main::access_routes::access_routes;
use dagnet_store::store::models::ControlStore;

pub fn person_routes<
    A: AuditAccess,
    F: crate::api::types::ServerConfiguration,
    W: crate::api::types::ChangeWatch,
>(
    key_prefix: &'static str,
) -> Router<ControlStore> {
    access_routes::<A>(key_prefix)
        .route(
            "/api/control/locations/{location_id}/targets/{target}/changes",
            get(crate::api::_helpers::transport::changes::subscribe_person::<W>),
        )
        .route(
            "/api/admin/server",
            get(crate::api::_helpers::transport::settings::server::<A, F>),
        )
        .route("/api/auth/cli/approve", post(approve))
        .route("/api/health/details", get(details::<A>))
        .route("/api/control/audit", get(read::<A>))
}
