use crate::api::_helpers::transport::service_keys::{optional, required};
use crate::api::models::KeyRefusals;
use axum::{Router, middleware};
use dagnet_store::store::models::ControlStore;

/// Require a service key, or pass requests without one to the configured person sign-in.
pub(in crate::api) fn service_key_routes(
    store: &ControlStore,
    routes: Router<ControlStore>,
    prefix: &'static str,
    keys_only: bool,
) -> Router<ControlStore> {
    let state = ((store.clone(), KeyRefusals::default()), prefix);
    if keys_only {
        routes.route_layer(middleware::from_fn_with_state(state, required))
    } else {
        routes.route_layer(middleware::from_fn_with_state(state, optional))
    }
}
