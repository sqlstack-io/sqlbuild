use crate::api::{
    _helpers::browser::password_sessions::{current, logout},
    constants::PASSWORD_BODY_BYTES,
    main::browser::_authenticate_browser::authenticate_browser,
    models::BrowserNames,
};
use axum::{
    Extension, Router,
    extract::DefaultBodyLimit,
    middleware,
    routing::{get, post},
};
use dagnet_store::store::models::ControlStore;
/// Routes that act on the caller's own session.
pub(in crate::api) fn session_routes(
    store: &ControlStore,
    names: BrowserNames,
) -> Router<ControlStore> {
    Router::new()
        .route("/api/auth/session", get(current))
        .route("/api/auth/logout", post(logout))
        .route_layer(middleware::from_fn_with_state(
            (store.clone(), names),
            authenticate_browser,
        ))
        .layer(Extension(names))
        .layer(DefaultBodyLimit::max(PASSWORD_BODY_BYTES))
}
