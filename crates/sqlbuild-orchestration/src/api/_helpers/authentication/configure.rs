//! Build the configured sign-in routes and group mapping before migrations or HTTP startup.
use crate::api::_helpers::authentication::person_routes::person_routes;
use crate::api::constants::LOGIN_PAGE;
use crate::authorization::models::Action;
use dagnet_server::api::main::browser::password_routes::password_routes;

use crate::authorization::constants::SERVICE_KEY_PREFIX;
use dagnet_server::api::main::identity::service_key_routes::service_key_routes;
use std::net::SocketAddr;

use axum::routing::get;
use axum::{Extension, Router, middleware};

use crate::api::_helpers::authentication::anonymous_access::{AnonymousSettings, admit};
use crate::api::_helpers::authentication::proxy_warnings::warn_plain_http_keys;
use crate::api::_helpers::authentication::service_keys;
use crate::api::models::AnonymousRunReads;
use crate::api::models::{ApiAuthentication, DevelopmentScope, HumanLogin, LoginMode};
use dagnet_server::api::main::transport::parse_origin_with::parse_origin_with;
use dagnet_server::api::models::GroupRole;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// The sign-in routes for `login`, behind the routes `anonymous` opens to requests without credentials; development signs every request in as its person, so it never reads runs anonymously.
pub(crate) async fn configure(
    store: &ControlStore,
    (
        ApiAuthentication {
            login,
            default_role,
        },
        anonymous,
    ): (ApiAuthentication, AnonymousSettings),
    address: SocketAddr,
) -> Result<
    (
        Option<DevelopmentScope>,
        Router<ControlStore>,
        Vec<GroupRole>,
    ),
    ControlError,
> {
    let anonymous = match login {
        HumanLogin::Development(_) => (anonymous.0, AnonymousRunReads::default()),
        _ => anonymous,
    };
    let group_roles = match &login {
        HumanLogin::Oidc(settings) => settings.group_roles.clone(),
        _ => Vec::new(),
    };
    let origin = match &login {
        HumanLogin::Password(origin) => Some(origin.as_str()),
        HumanLogin::TrustedProxy(settings) => Some(settings.origin.as_str()),
        HumanLogin::Oidc(settings) => Some(settings.origin.as_str()),
        HumanLogin::None | HumanLogin::Development(_) => None,
    };
    if !matches!(login, HumanLogin::Development(_)) {
        warn_plain_http_keys(address, origin);
    }
    let configured_origin: Option<String> = origin.map(str::to_owned);
    let login_mode = match &login {
        HumanLogin::Oidc(_) => LoginMode::Oidc,
        HumanLogin::TrustedProxy(_) => LoginMode::TrustedProxy,
        HumanLogin::Development(_) => LoginMode::Disabled,
        HumanLogin::None => LoginMode::Keys,
        HumanLogin::Password(_) => LoginMode::Password,
    };
    let (development, routes, proxy) = match login {
        HumanLogin::None => (
            None,
            service_key_routes(store, person_routes(), SERVICE_KEY_PREFIX, true)
                .route("/api/auth/login-mode", get(service_keys::keys_only_mode)),
            None,
        ),
        HumanLogin::Development(scope) => {
            if !address.ip().is_loopback() && !scope.listens_beyond_loopback {
                return Err(ControlError::Invalid(
                    "disabled authentication requires a loopback listener".into(),
                ));
            }
            let person = scope.principal_id;
            (
                Some(scope),
                person_routes().route_layer(middleware::from_fn_with_state(
                    person,
                    dagnet_server::api::main::identity::authenticate_development::authenticate_development,
                )),
                None,
            )
        }
        HumanLogin::Password(origin) => (
            None,
            password_routes::<Action>(person_routes(), LOGIN_PAGE, store, origin)?,
            None,
        ),
        HumanLogin::TrustedProxy(settings) => {
            let (routes, proxy) = dagnet_server::api::main::browser::proxy_routes::proxy_routes(
                person_routes(),
                LOGIN_PAGE,
                store,
                settings,
            )?;
            (None, routes, Some(proxy))
        }
        HumanLogin::Oidc(settings) => (
            None,
            dagnet_server::api::main::browser::oidc_routes::oidc_routes(
                person_routes(),
                LOGIN_PAGE,
                store,
                dagnet_server::api::main::identity::configure_oidc::configure_oidc(settings)?,
            )
            .await?,
            None,
        ),
    };
    let browser_origin: Option<String> = configured_origin
        .as_deref()
        .map(|origin| parse_origin_with(origin, "browser", true))
        .transpose()?;
    Ok((
        development,
        admit(store, (anonymous, browser_origin, proxy), routes)
            .layer(Extension(default_role))
            .layer(Extension(login_mode)),
        group_roles,
    ))
}
