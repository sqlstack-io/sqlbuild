use crate::api::_helpers::resources::{person_operations, person_reads, person_republish};
use axum::{
    Router,
    routing::{get, post},
};
use dagnet_store::store::models::ControlStore;
pub(crate) fn anonymous_routes(store: &ControlStore) -> (Router, Router) {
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
    (republish, run_reads)
}
