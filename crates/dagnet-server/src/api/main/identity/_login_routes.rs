use crate::api::main::{
    browser::_password_routes::password_routes,
    identity::{_keys_only_mode::keys_only_mode, _service_key_routes::service_key_routes},
};
use crate::api::models::{DevelopmentScope, HumanLogin, LoginPage, ProxySettings};
use axum::{Router, middleware, routing::get};
use dagnet_auth::access::types::AccessAction;
use dagnet_store::store::{errors::ControlError, models::ControlStore};
pub(in crate::api) async fn login_routes<A: AccessAction + Send + Sync>(
    (person, page): (Router<ControlStore>, LoginPage),
    store: &ControlStore,
    login: HumanLogin,
    address: std::net::SocketAddr,
) -> Result<
    (
        Option<DevelopmentScope>,
        Router<ControlStore>,
        Option<std::sync::Arc<ProxySettings>>,
    ),
    ControlError,
> {
    Ok(match login {
        HumanLogin::None => (
            None,
            service_key_routes(store, person, page.browser.key_prefix, true)
                .route("/api/auth/login-mode", get(keys_only_mode)),
            None,
        ),
        HumanLogin::Development(scope) => {
            scope.check_listener(address)?;
            let principal = scope.principal_id;
            (
                Some(scope),
                person.route_layer(middleware::from_fn_with_state(
                    principal,
                    crate::api::main::identity::_authenticate_development::authenticate_development,
                )),
                None,
            )
        }
        HumanLogin::Password(origin) => (
            None,
            password_routes::<A>(person, page, store, origin)?,
            None,
        ),
        HumanLogin::TrustedProxy(settings) => {
            let (routes, proxy) = crate::api::main::browser::_proxy_routes::proxy_routes(
                person, page, store, settings,
            )?;
            (None, routes, Some(proxy))
        }
        HumanLogin::Oidc(settings) => (
            None,
            crate::api::main::browser::_oidc_routes::oidc_routes(
                person,
                page,
                store,
                settings.try_into()?,
            )
            .await?,
            None,
        ),
    })
}
