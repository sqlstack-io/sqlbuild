use crate::api::_helpers::resources::{person_operations, person_reads, person_republish};
use axum::{Router, routing::get};
use dagnet_store::store::models::ControlStore;
pub(crate) fn anonymous_routes(store: &ControlStore) -> (Router, Router) {
    let republish: Router = Router::new()
        .merge(
            dagnet_server::api::main::transport::republish_routes::republish_routes::<
                crate::platform::models::LocationWorkRecord,
            >(),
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
        .merge(
            dagnet_server::api::main::transport::run_detail_routes::run_detail_routes::<
                crate::authorization::models::Action,
                crate::runs::models::SqlRunHost,
            >(),
        )
        .merge(
            dagnet_server::api::main::transport::output_lines_route::output_lines_route::<
                crate::authorization::models::Action,
            >(),
        )
        .with_state(store.clone());
    (republish, run_reads)
}
