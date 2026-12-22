use crate::api::{
    main::{
        browser::{_authenticate_browser::authenticate_browser, _session_routes::session_routes},
        identity::_service_key_routes::service_key_routes,
    },
    models::BrowserNames,
};
use axum::{Router, middleware};
use dagnet_store::store::models::ControlStore;
/// Session-authenticated person routes, plus routes acting on the caller's own session.
pub(in crate::api) fn protected(
    store: &ControlStore,
    person: Router<ControlStore>,
    names: BrowserNames,
) -> Router<ControlStore> {
    service_key_routes(
        store,
        person.route_layer(middleware::from_fn_with_state(
            (store.clone(), names),
            authenticate_browser,
        )),
        names.key_prefix,
        false,
    )
    .merge(session_routes(store, names))
}
