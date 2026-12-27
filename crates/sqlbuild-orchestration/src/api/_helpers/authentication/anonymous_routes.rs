use crate::authorization::models::Action;
use crate::runs::models::SqlRunHost;
use axum::Router;
use dagnet_store::store::models::ControlStore;
pub(crate) fn anonymous_routes(store: &ControlStore) -> (Router, Router) {
    let republish: Router = Router::new()
        .merge(
            dagnet_server::api::main::transport::republish_routes::republish_routes::<
                crate::platform::models::LocationWorkRecord,
            >(),
        )
        .merge(dagnet_server::api::main::transport::discovered_route::discovered_route::<Action>())
        .with_state(store.clone());
    let run_reads: Router = Router::new()
        .merge(
            dagnet_server::api::main::transport::run_listing_routes::run_listing_routes::<
                Action,
                SqlRunHost,
            >(),
        )
        .merge(
            dagnet_server::api::main::transport::run_detail_routes::run_detail_routes::<
                Action,
                SqlRunHost,
            >(),
        )
        .merge(
            dagnet_server::api::main::transport::output_lines_route::output_lines_route::<Action>(),
        )
        .with_state(store.clone());
    (republish, run_reads)
}
