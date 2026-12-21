use crate::api::{
    _helpers::identity::oidc::{callback, login},
    main::{
        browser::{_cli_login_routes::cli_login_routes, _guard::guard, _protected::protected},
        identity::_oidc_client::oidc_client,
    },
    models::{BrowserLoginMethod, BrowserOrigin, LoginPage, OidcRuntime},
};
use axum::{Extension, Router, middleware, routing::get};
use dagnet_store::store::{errors::ControlError, models::ControlStore};
use std::sync::Arc;
pub(in crate::api) async fn oidc_routes(
    person: Router<ControlStore>,
    page: LoginPage,
    store: &ControlStore,
    runtime: OidcRuntime,
) -> Result<Router<ControlStore>, ControlError> {
    oidc_client(&runtime).await?;
    Ok(Router::new()
        .route("/api/auth/oidc/login", get(login))
        .route("/api/auth/oidc/callback", get(callback))
        .merge(protected(store, person, page.browser))
        .merge(cli_login_routes(BrowserLoginMethod::Oidc, page))
        .layer(middleware::from_fn_with_state(page.browser, guard))
        .layer(Extension(BrowserOrigin(runtime.settings.origin.clone())))
        .layer(Extension(page))
        .layer(Extension(Arc::new(runtime))))
}
