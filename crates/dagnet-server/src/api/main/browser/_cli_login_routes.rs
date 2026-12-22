use crate::api::{
    _helpers::browser::cli_login::{claim, page, script, start},
    constants::PASSWORD_BODY_BYTES,
    models::{BrowserLoginMethod, LoginPage},
};
use axum::{
    Extension, Router,
    extract::DefaultBodyLimit,
    routing::{get, post},
};
use dagnet_store::store::models::ControlStore;
pub(in crate::api) fn cli_login_routes(
    method: BrowserLoginMethod,
    settings: LoginPage,
) -> Router<ControlStore> {
    Router::new()
        .route("/auth/cli", get(page))
        .route("/auth/cli.js", get(script))
        .route("/api/auth/cli/start", post(start))
        .route("/api/auth/cli/claim", post(claim))
        .layer(Extension(method))
        .layer(Extension(settings))
        .layer(DefaultBodyLimit::max(PASSWORD_BODY_BYTES))
}
