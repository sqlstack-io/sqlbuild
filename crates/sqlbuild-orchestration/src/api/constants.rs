//! The server's own HTTP limits, cookies, headers and paths.

pub(crate) const PASSWORD_COOKIE: &str = "__Host-sqb-session";
pub(crate) const PASSWORD_CSRF_COOKIE: &str = "__Host-sqb-csrf";
pub(crate) const PASSWORD_CSRF_HEADER: &str = "x-sqb-csrf";
pub(crate) const PROXY_USER_HEADER: &str = "x-sqb-user";
pub(crate) const OIDC_FLOW_COOKIE: &str = "__Host-sqb-oidc";
#[cfg(unix)]
pub(crate) const DOCKER_IMAGE_HEX_LENGTH: usize = 64;

pub(crate) const BROWSER_NAMES: dagnet_server::api::models::BrowserNames =
    dagnet_server::api::models::BrowserNames {
        session_cookie: PASSWORD_COOKIE,
        csrf_cookie: PASSWORD_CSRF_COOKIE,
        csrf_header: PASSWORD_CSRF_HEADER,
        key_prefix: crate::authorization::constants::SERVICE_KEY_PREFIX,
    };
pub(crate) const LOGIN_PAGE: dagnet_server::api::models::LoginPage =
    dagnet_server::api::models::LoginPage {
        product: "SQLBuild",
        command: "sqb",
        browser: BROWSER_NAMES,
        return_cookie: "__Host-sqb-cli-return",
        flow_cookie: OIDC_FLOW_COOKIE,
        username_header: PROXY_USER_HEADER,
        principal_prefix: crate::authorization::constants::PROXY_PRINCIPAL_PREFIX,
    };
pub(crate) const MACHINE_RELEASE: dagnet_server::api::models::MachineRelease =
    dagnet_server::api::models::MachineRelease {
        product: LOGIN_PAGE.product,
        header: crate::releases::constants::VERSION_HEADER,
        version: crate::releases::main::release_version::release_version,
    };
