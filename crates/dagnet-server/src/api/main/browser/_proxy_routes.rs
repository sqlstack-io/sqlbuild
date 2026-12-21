use crate::api::main::identity::_service_key_routes::service_key_routes;
use crate::api::main::transport::parse_origin_with::parse_origin_with;
use crate::api::models::BrowserOrigin;
use crate::api::models::ProxyLogoutUrl;
use crate::api::models::{ProxySettings, TrustedProxyAuthentication};
use crate::api::{
    _helpers::identity::{
        proxy_warnings::warn_plain_http_origin,
        trusted_proxy::{authenticate, note_untrusted_sources},
    },
    main::browser::{_guard::guard, _session_routes::session_routes},
    models::LoginPage,
};
use crate::api::{main::browser::_cli_login_routes::cli_login_routes, models::BrowserLoginMethod};
use axum::{Extension, Router, middleware};
use dagnet_api::api::constants::HTTP_SCHEME;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use std::sync::Arc;

/// The trusted-proxy sign-in routes, and the proxy settings they check requests against.
pub(in crate::api) fn proxy_routes(
    person: Router<ControlStore>,
    page: LoginPage,
    store: &ControlStore,
    settings: TrustedProxyAuthentication,
) -> Result<(Router<ControlStore>, Arc<ProxySettings>), ControlError> {
    let origin = BrowserOrigin(parse_origin_with(&settings.origin, "trusted-proxy", true)?);
    let settings = Arc::new(ProxySettings::new(
        settings,
        (page.username_header, page.browser.csrf_header),
    )?);
    if origin.0.starts_with(&format!("{HTTP_SCHEME}://")) {
        warn_plain_http_origin(&origin.0);
    }
    let mut routes = Router::new()
        .merge(service_key_routes(
            store,
            person.route_layer(middleware::from_fn_with_state(
                (store.clone(), page),
                authenticate,
            )),
            page.browser.key_prefix,
            false,
        ))
        .merge(session_routes(store, page.browser))
        .merge(cli_login_routes(BrowserLoginMethod::Proxy, page))
        .layer(middleware::from_fn_with_state(page.browser, guard))
        .layer(middleware::from_fn(note_untrusted_sources));
    if let Some(url) = settings.logout_url.clone() {
        routes = routes.layer(Extension(ProxyLogoutUrl(url)));
    }
    Ok((
        routes
            .layer(Extension(origin))
            .layer(Extension(Arc::clone(&settings))),
        settings,
    ))
}
