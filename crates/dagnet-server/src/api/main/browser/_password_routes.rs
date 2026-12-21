use crate::api::{
    _helpers::browser::password_sessions::{change_password, create_person, login},
    constants::PASSWORD_BODY_BYTES,
    main::{
        browser::{
            _authenticate_browser::authenticate_browser, _cli_login_routes::cli_login_routes,
            _guard::guard, _protected::protected,
        },
        transport::parse_origin_with::parse_origin_with,
    },
    models::{BrowserLoginMethod, BrowserOrigin, LoginPage},
};
use axum::{Extension, Router, extract::DefaultBodyLimit, middleware, routing::post};
use dagnet_auth::access::types::AccessAction;
use dagnet_store::store::{errors::ControlError, models::ControlStore};
pub(in crate::api) fn password_routes<A: AccessAction + Send + Sync>(
    person: Router<ControlStore>,
    page: LoginPage,
    store: &ControlStore,
    origin: String,
) -> Result<Router<ControlStore>, ControlError> {
    let origin = BrowserOrigin(parse_origin_with(&origin, "password", false)?);
    let protected = protected(store, person, page.browser).merge(
        Router::new()
            .route("/api/auth/password", post(change_password))
            .route("/api/auth/password/people", post(create_person::<A>))
            .route_layer(middleware::from_fn_with_state(
                (store.clone(), page.browser),
                authenticate_browser,
            )),
    );
    Ok(protected
        .route("/api/auth/password/login", post(login))
        .merge(cli_login_routes(BrowserLoginMethod::Password, page))
        .layer(DefaultBodyLimit::max(PASSWORD_BODY_BYTES))
        .layer(middleware::from_fn_with_state(page.browser, guard))
        .layer(Extension(page.browser))
        .layer(Extension(origin)))
}
