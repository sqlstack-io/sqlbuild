//! Build the configured sign-in routes and group mapping before migrations or HTTP startup.

use std::net::SocketAddr;

use axum::{Extension, Router};

use crate::api::_helpers::identity::anonymous_access::{AnonymousSettings, admit};
use crate::api::_helpers::identity::proxy_warnings::warn_plain_http_keys;
use crate::api::main::transport::parse_origin_with::parse_origin_with;
use crate::api::models::AnonymousRunReads;
use crate::api::models::GroupRole;
use crate::api::models::LoginPage;
use crate::api::models::{ApiAuthentication, DevelopmentScope, HumanLogin, LoginMode};
use dagnet_auth::access::types::AccessAction;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// The sign-in routes for `login`, behind the routes `anonymous` opens to requests without credentials; development signs every request in as its person, so it never reads runs anonymously.
pub async fn configure<A: AccessAction + Send + Sync, F: Clone + Send + Sync + 'static>(
    (person, openings, page): (Router<ControlStore>, (Router, Router), LoginPage),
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
    let origin = login.origin();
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
    let (development, routes, proxy) =
        crate::api::main::identity::_login_routes::login_routes::<A>(
            (person, page),
            store,
            login,
            address,
        )
        .await?;
    let browser_origin: Option<String> = configured_origin
        .as_deref()
        .map(|origin| parse_origin_with(origin, "browser", true))
        .transpose()?;
    Ok((
        development,
        admit::<F>(openings, (anonymous, browser_origin, proxy), routes)
            .layer(Extension(default_role))
            .layer(Extension(login_mode)),
        group_roles,
    ))
}
